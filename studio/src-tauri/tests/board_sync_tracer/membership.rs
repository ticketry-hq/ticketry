use serde_json::json;
use std::time::Duration;
use ticketry_settings::{BoardPersonChoice, assign_board_person};
use ticketry_work_management::activate_board_sharing;

use super::{BoardBackend, BoardLink, baseline, sync, whole_board::field};

#[tokio::test]
async fn removal_denies_the_old_membership_after_restart() {
    let (mut source, ticket, _) = baseline().await;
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
    let mut link = BoardLink::new();
    sync(&source, &peer, &mut link).await;
    let result = field(
        &source,
        "mutation($mac:String!){remove_board_mac(mac_id:$mac)}",
        json!({"mac":peer.mac_id()}),
        "remove_board_mac",
    )
    .await;
    assert_eq!(result, true);

    assert_revoked(&source, &peer, &mut link).await;
    source.restart().await;
    assert_revoked(&source, &peer, &mut link).await;
    let people = field(
        &source,
        "{boardPeople{nodes{name}}}",
        json!({}),
        "boardPeople",
    )
    .await;
    assert!(
        people["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|person| person["name"] == "Morgan")
    );
    let saved = field(
        &source,
        "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{id}}}",
        json!({"id":ticket}),
        "worktrackerIssue",
    )
    .await;
    assert_eq!(saved["nodes"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn leaving_keeps_the_copy_and_continues_its_ordinary_counter() {
    let (mut source, module, project) = baseline().await;
    let kind = super::relationships::task_type(&source, &project).await;
    let peer = BoardBackend::joined_from(&source, 1_000).await;
    activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    source.install_sync(&[&peer]).await;
    assert_eq!(
        field(
            &source,
            "mutation{leave_shared_board}",
            json!({}),
            "leave_shared_board"
        )
        .await,
        true,
    );
    source.restart().await;
    let created = field(
        &source,
        "mutation($p:String!,$t:String!,$m:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:\"Independent task\"){sequenceId parentId}}",
        json!({"p":project,"t":kind["id"],"m":module}),
        "create_work_item",
    )
    .await;
    assert_eq!(created["sequenceId"], "2");
    let parent = uuid::Uuid::parse_str(created["parentId"].as_str().unwrap()).unwrap();
    assert_eq!(parent, uuid::Uuid::parse_str(&module).unwrap());
    assert_revoked(&source, &peer, &mut BoardLink::new()).await;
}

async fn assert_revoked(source: &BoardBackend, peer: &BoardBackend, link: &mut BoardLink) {
    let (mut stream, _other_end) = link.restore();
    let events = source.events();
    let error = tokio::time::timeout(
        Duration::from_secs(1),
        ticketry_board_sync::synchronize(source.database(), &events, peer.mac_id(), &mut stream),
    )
    .await
    .expect("revocation must reject before opening the exchange")
    .unwrap_err();
    assert!(
        error.to_string().contains("membership was revoked"),
        "{error}"
    );
    link.cut().await;
}

#[tokio::test]
async fn a_connected_leave_returns_its_unused_reserve_once() {
    use ticketry_work_management::{
        accept_board_leave, acknowledge_board_leave, board_leave_delivery, leave_board_for_peer,
    };

    let (source, module, project) = baseline().await;
    let kind = super::relationships::task_type(&source, &project).await;
    // Real Join includes the source Mac's membership in its snapshot.
    // This paired fixture takes the same snapshot before enabling capture.
    assign_board_person(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    let mut peer = BoardBackend::joined_from(&source, 1_000).await;
    let other = BoardBackend::joined_from(&source, 1_001).await;
    activate_board_sharing(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Casey"),
    )
    .await
    .unwrap();
    source.install_sync(&[&peer, &other]).await;
    assign_board_person(
        peer.database(),
        "Peer",
        BoardPersonChoice::new_person("Morgan"),
    )
    .await
    .unwrap();
    assign_board_person(
        other.database(),
        "Other",
        BoardPersonChoice::new_person("Lee"),
    )
    .await
    .unwrap();
    assert_eq!(
        reserve_ticket(&peer, &module, &project, &kind["id"], "Ends on peer").await,
        "2"
    );
    sync(&source, &other, &mut BoardLink::new()).await;
    sync(&source, &peer, &mut BoardLink::new()).await;
    sync(&source, &other, &mut BoardLink::new()).await;

    let request = uuid::Uuid::new_v4().to_string();
    let receipt = leave_board_for_peer(peer.database(), &request, source.mac_id())
        .await
        .unwrap();
    assert!(
        accept_board_leave(source.database(), source.mac_id(), &receipt)
            .await
            .is_err()
    );
    assert!(
        accept_board_leave(source.database(), peer.mac_id(), &receipt)
            .await
            .unwrap()
    );
    // Lose the successful answer and restart the donor after its departure.
    peer.restart().await;
    assert!(
        ticketry_settings::has_departed(peer.database(), peer.mac_id())
            .await
            .unwrap()
    );
    let (replay, acknowledged) = board_leave_delivery(peer.database(), &request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(replay, receipt);
    assert_eq!(replay.recipient(), source.mac_id());
    assert!(!acknowledged);
    assert!(
        leave_board_for_peer(peer.database(), &request, other.mac_id())
            .await
            .is_err()
    );
    assert!(
        acknowledge_board_leave(peer.database(), &request, other.mac_id())
            .await
            .is_err()
    );
    assert!(
        accept_board_leave(other.database(), peer.mac_id(), &replay)
            .await
            .is_err()
    );
    assert!(
        !accept_board_leave(source.database(), peer.mac_id(), &replay)
            .await
            .unwrap()
    );
    acknowledge_board_leave(peer.database(), &request, source.mac_id())
        .await
        .unwrap();
    peer.restart().await;
    assert_eq!(
        board_leave_delivery(peer.database(), &request)
            .await
            .unwrap(),
        Some((receipt, true))
    );
    assert_eq!(
        reserve_ticket(
            &source,
            &module,
            &project,
            &kind["id"],
            "Uses returned tail"
        )
        .await,
        "3"
    );
}

async fn reserve_ticket(
    board: &BoardBackend,
    module: &str,
    project: &str,
    kind: &serde_json::Value,
    name: &str,
) -> String {
    field(
        board,
        "mutation($p:String!,$t:String!,$m:String!,$n:String!){create_work_item(project_id:$p,issue_type_id:$t,parent_id:$m,name:$n){sequenceId}}",
        json!({"p":project,"t":kind,"m":module,"n":name}),
        "create_work_item",
    ).await["sequenceId"].as_str().unwrap().to_owned()
}
