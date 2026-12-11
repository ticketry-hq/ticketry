use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{Value, json};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    JoinBoardRequest, activate_board_sharing, join_shared_board, prepare_board_join_offer,
};

use super::{
    BoardBackend, BoardLink, baseline, edit, pair,
    relationships::{task, task_type},
    sync,
    ticket_history::history,
    whole_board::field,
};

#[tokio::test]
async fn an_unseen_edit_keeps_the_ticket_under_either_clock_order() {
    for faster_deleter in [true, false] {
        let (left, right, issue, _) = pair().await;
        let mut link = BoardLink::new();
        left.set_clock_millis(if faster_deleter { 9_000 } else { 10 })
            .await;
        right
            .set_clock_millis(if faster_deleter { 10 } else { 9_000 })
            .await;
        delete(&left, &issue).await;
        edit(&right, &issue, Some("Unseen edit"), None).await;
        edit(&right, &issue, None, Some("Another unseen edit")).await;
        assert!(read(&left, &issue).await.is_none());
        sync(&left, &right, &mut link).await;
        assert_eq!(read(&left, &issue).await, read(&right, &issue).await);
        assert_eq!(read(&right, &issue).await.unwrap()["name"], "Unseen edit");
        let lines = history(&right, &issue).await;
        assert_eq!(lines, history(&left, &issue).await);
        let settlements = lines
            .iter()
            .filter(|line| line["field"] == "delete")
            .collect::<Vec<_>>();
        assert_eq!(settlements.len(), 1);
        assert_eq!(settlements[0]["winningMacId"], right.mac_id());
        assert_eq!(settlements[0]["replacedMacId"], left.mac_id());
        // The second delete is causal even with the slower wall clock.
        left.set_clock_millis(1).await;
        delete(&left, &issue).await;
        sync(&left, &right, &mut link).await;
        assert!(read(&right, &issue).await.is_none());
        assert!(read(&left, &issue).await.is_none());
    }
}

#[tokio::test]
async fn an_unseen_child_keeps_its_parent_when_the_parent_was_deleted_while_apart() {
    let (left, parent, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let child = task(&right, &parent, &project, &kind["id"], "New child").await;
    delete(&left, &parent).await;
    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;
    assert!(read(&left, &parent).await.is_some());
    assert!(read(&right, &parent).await.is_some());
    assert_eq!(
        read(&left, child.as_str().unwrap()).await.unwrap()["name"],
        "New child"
    );
    assert_eq!(
        history(&left, &parent).await,
        history(&right, &parent).await
    );
}

pub(super) async fn delete(board: &BoardBackend, id: &str) {
    assert_eq!(
        field(
            board,
            "mutation($id:String!){delete_work_item(id:$id)}",
            json!({"id":id}),
            "delete_work_item",
        )
        .await,
        true
    );
}

pub(super) async fn read(board: &BoardBackend, id: &str) -> Option<Value> {
    field(
        board,
        "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{id name parentId}}}",
        json!({"id":id}),
        "worktrackerIssue",
    )
    .await["nodes"]
        .as_array()
        .unwrap()
        .first()
        .cloned()
}

#[tokio::test]
async fn an_unseen_label_keeps_the_ticket_and_its_existing_labels() {
    let (left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let work_item = task(&left, &module, &project, &kind["id"], "Tagged task").await;
    let issue = work_item.as_str().unwrap().to_owned();
    add_tag(&left, &issue, "existing").await;
    assert_eq!(tags(&left, &issue).await, ["existing"]);
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    delete(&left, &issue).await;
    assert!(read(&left, &issue).await.is_none());
    add_tag(&right, &issue, "unseen").await;
    assert_eq!(tags(&right, &issue).await, ["existing", "unseen"]);
    sync(&left, &right, &mut BoardLink::new()).await;
    for board in [&left, &right] {
        assert_eq!(tags(board, &issue).await, ["existing", "unseen"]);
        assert!(
            history(board, &issue)
                .await
                .iter()
                .any(|line| line["field"] == "delete")
        );
    }
}

#[tokio::test]
async fn a_drained_peer_can_still_have_an_unseen_join_that_needs_the_tombstone() {
    let (mut deleting, module, project) = baseline().await;
    let kind = task_type(&deleting, &project).await;
    let issue = task(&deleting, &module, &project, &kind["id"], "Tagged task").await;
    let issue = issue.as_str().unwrap();
    add_tag(&deleting, issue, "existing").await;
    let actor = activate_board_sharing(
        deleting.database(),
        "Deleting Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let peer = BoardBackend::start(1_000).await;
    super::join::join(&deleting, &peer, &actor.person_id).await;
    let mut peer_link = BoardLink::new();
    sync(&deleting, &peer, &mut peer_link).await;

    let joining = BoardBackend::start(2_000).await;
    let offer = prepare_board_join_offer(peer.database(), joining.mac_id(), joining.mac_id())
        .await
        .unwrap();
    delete(&deleting, issue).await;
    for _ in 0..3 {
        sync(&deleting, &peer, &mut peer_link).await;
    }
    assert!(read(&peer, issue).await.is_none());

    deleting.restart().await;
    let drained = deleting
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_changes c
             JOIN board_sync_peer_acks a ON a.peer_id = ?
             JOIN board_sync_peers p ON p.peer_id = a.peer_id
             WHERE c.table_name = 'worktracker_issue' AND c.row_id = ? AND c.present = 0
               AND c.sequence <= a.received_through AND a.drain_through <= p.received_through
               AND NOT EXISTS (SELECT 1 FROM board_macs WHERE id NOT IN (?, ?))
               AND NOT EXISTS (SELECT 1 FROM board_sync_join_pins)",
            [
                peer.mac_id().into(),
                issue.replace('-', "").into(),
                deleting.mac_id().into(),
                peer.mac_id().into(),
            ],
        ))
        .await
        .unwrap();
    assert!(
        drained.is_some(),
        "the only known peer has drained its delete acknowledgement"
    );

    join_shared_board(
        joining.database(),
        JoinBoardRequest {
            data_directory: joining.data_directory(),
            joining_mac_id: joining.mac_id(),
            authenticated_peer: peer.mac_id(),
            snapshot: &offer.snapshot,
            numbers: &offer.numbers,
            mac_name: "Joining Mac",
            person: BoardPersonChoice::Existing(actor.person_id),
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
        },
    )
    .await
    .unwrap();
    add_tag(&joining, issue, "unseen").await;
    sync(&peer, &joining, &mut BoardLink::new()).await;
    sync(&deleting, &peer, &mut peer_link).await;
    assert_eq!(tags(&deleting, issue).await, ["existing", "unseen"]);
    assert_eq!(
        history(&deleting, issue).await,
        history(&joining, issue).await
    );
}

pub(super) async fn tags(board: &BoardBackend, id: &str) -> Vec<String> {
    let rows = field(
        board,
        "{worktrackerIssueLabels{nodes{issueId label{name}}}}",
        json!({}),
        "worktrackerIssueLabels",
    )
    .await;
    let id = uuid::Uuid::parse_str(id).unwrap();
    let mut names = rows["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|node| {
            node["issueId"]
                .as_str()
                .and_then(|raw| uuid::Uuid::parse_str(raw).ok())
                == Some(id)
        })
        .map(|node| node["label"]["name"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    names.sort_unstable();
    names
}

pub(super) async fn add_tag(board: &BoardBackend, id: &str, tag: &str) {
    field(
        board,
        "mutation($id:String!,$tag:String!){update_work_item(id:$id,tag_names:[$tag]){id}}",
        json!({"id":id, "tag":tag}),
        "update_work_item",
    )
    .await;
}

#[tokio::test]
async fn independently_deleted_tickets_show_each_mac_that_deleted_them() {
    let (first, issue, _) = baseline().await;
    let second = BoardBackend::joined_from(&first, 1_000).await;
    let editor = BoardBackend::joined_from(&first, 2_000).await;
    first.install_sync(&[&second, &editor]).await;

    delete(&first, &issue).await;
    delete(&second, &issue).await;
    edit(&editor, &issue, Some("Edit while two Macs delete"), None).await;

    sync(&first, &editor, &mut BoardLink::new()).await;
    sync(&first, &second, &mut BoardLink::new()).await;
    sync(&second, &editor, &mut BoardLink::new()).await;
    let expected = history(&first, &issue).await;
    assert_eq!(history(&second, &issue).await, expected);
    assert_eq!(history(&editor, &issue).await, expected);
    for board in [&first, &second] {
        assert!(expected
            .iter()
            .any(|entry| entry["field"] == "delete" && entry["replacedMacId"] == board.mac_id()));
    }
}

#[tokio::test]
async fn a_new_blocker_keeps_its_deleted_endpoint() {
    let (left, module, project) = baseline().await;
    let kind = task_type(&left, &project).await;
    let task_to_keep = task(&left, &module, &project, &kind["id"], "Kept ticket").await;
    let blocked = task(&left, &module, &project, &kind["id"], "Adds blocker").await;
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;

    delete(&left, task_to_keep.as_str().unwrap()).await;
    super::relationships::set_blockers(&right, &blocked, &[&task_to_keep]).await;
    sync(&left, &right, &mut BoardLink::new()).await;
    for board in [&left, &right] {
        assert!(read(board, task_to_keep.as_str().unwrap()).await.is_some());
        let edges = field(
            board,
            "{worktrackerIssueBlockedBy{nodes{fromIssueId toIssueId}}}",
            json!({}),
            "worktrackerIssueBlockedBy",
        )
        .await;
        assert_eq!(edges["nodes"].as_array().unwrap().len(), 1);
        assert!(
            history(board, task_to_keep.as_str().unwrap())
                .await
                .iter()
                .any(|entry| entry["field"] == "delete")
        );
    }
}
