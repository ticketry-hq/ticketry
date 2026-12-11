//! CDN-3678: once a removal leaves one Mac, it keeps numbering tickets on its
//! own. The removed Mac's ranges stay retired: never reissued by the remover.

use std::collections::HashSet;

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_settings::{assign_board_person, BoardPersonChoice};
use ticketry_work_management::activate_board_sharing;

use super::{baseline, relationships, sync, whole_board::field, BoardBackend, BoardLink};

#[tokio::test]
async fn the_remaining_mac_numbers_alone_and_never_reissues_the_removed_ranges() {
    let (mut source, module, project) = baseline().await;
    let kind = relationships::task_type(&source, &project).await["id"].clone();
    let peer = BoardBackend::joined_from(&source, 1_000).await;
    activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    source.install_sync(&[&peer]).await;
    assign_board_person(
        peer.database(),
        "Peer",
        BoardPersonChoice::new_person("Morgan"),
    )
    .await
    .unwrap();
    let from_peer = create(&peer, &module, &project, &kind, "Made on the peer").await;
    let mut link = BoardLink::new();
    sync(&source, &peer, &mut link).await;
    let retired = ranges(&source, peer.mac_id()).await;
    assert_eq!(retired.len(), 1, "the peer holds its join reserve");
    let (first, last) = retired[0];
    assert!((first..=last).contains(&from_peer.parse::<i64>().unwrap()));

    assert_eq!(
        field(
            &source,
            "mutation($mac:String!){remove_board_mac(mac_id:$mac)}",
            json!({"mac":peer.mac_id()}),
            "remove_board_mac",
        )
        .await,
        true
    );

    // The removed Mac is never asked again: the link is down for good and
    // the source uses more than a whole reserve without it.
    let mut issued = HashSet::from(["1".to_owned(), from_peer.clone()]);
    for n in 0..=200 {
        let number = create(&source, &module, &project, &kind, &format!("Alone {n}")).await;
        check(&number, &mut issued, (first, last));
    }
    source.restart().await;
    let number = create(&source, &module, &project, &kind, "After restart").await;
    check(&number, &mut issued, (first, last));

    // Retired, not handed over: the remover's copy still records the range
    // as the removed Mac's, and the remover owns nothing inside it.
    assert_eq!(ranges(&source, peer.mac_id()).await, retired);
    let overlapping = source
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS n FROM board_number_ranges
             WHERE owner_mac <> ? AND first_number <= ? AND last_number >= ?",
            [peer.mac_id().into(), last.into(), first.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "n")
        .unwrap();
    assert_eq!(overlapping, 0);
    let numbers = field(
        &source,
        "{worktrackerIssue{nodes{sequenceId}}}",
        json!({}),
        "worktrackerIssue",
    )
    .await["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["sequenceId"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(numbers.len(), issued.len());
    assert_eq!(numbers.into_iter().collect::<HashSet<_>>(), issued);
}

fn check(number: &str, issued: &mut HashSet<String>, (first, last): (i64, i64)) {
    let value = number.parse::<i64>().unwrap();
    assert!(value < 100_000, "{number} left the ordinary numbers");
    assert!(
        !(first..=last).contains(&value),
        "{number} reissues the removed Mac's range"
    );
    assert!(issued.insert(number.to_owned()), "{number} issued twice");
}

async fn create(
    board: &BoardBackend,
    module: &str,
    project: &str,
    kind: &Value,
    name: &str,
) -> String {
    field(
        board,
        "mutation($p:String!,$t:String!,$m:String!,$n:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:$n){sequenceId}}",
        json!({"p":project,"t":kind,"m":module,"n":name}),
        "create_work_item",
    )
    .await["sequenceId"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn ranges(board: &BoardBackend, owner: &str) -> Vec<(i64, i64)> {
    board
        .database()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT first_number, last_number FROM board_number_ranges
             WHERE owner_mac = ? ORDER BY first_number",
            [owner.into()],
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| {
            (
                row.try_get("", "first_number").unwrap(),
                row.try_get("", "last_number").unwrap(),
            )
        })
        .collect()
}
