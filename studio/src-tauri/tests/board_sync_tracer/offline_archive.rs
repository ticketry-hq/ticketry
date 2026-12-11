//! CDN-3676: archiving while the other Mac is unreachable converges, and
//! edits made apart on the archived subtree survive the catch-up.

use serde_json::{json, Value};

use super::{baseline, relationships, sync, whole_board::field, BoardBackend, BoardLink};

const ROWS: &str = "{ worktrackerIssue { nodes { id name description isArchived } } }";

#[tokio::test]
async fn an_offline_archive_and_offline_edits_converge_on_both_boards() {
    let (left, module, project) = baseline().await;
    let kind = relationships::task_type(&left, &project).await["id"].clone();
    let child = relationships::task(&left, &module, &project, &kind, "Child").await;
    let child = child.as_str().unwrap().to_owned();
    let right = BoardBackend::joined_from(&left, 1_000).await;
    left.install_sync(&[&right]).await;
    let mut feed = right.status(&project, None);
    assert_eq!(feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");
    let mut left_feed = left.status(&project, None);
    assert_eq!(left_feed.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(left_feed.next().await["__typename"], "RunStatusCaughtUp");

    // Apart: the right Mac edits the module and its child; the left Mac
    // archives the module, which archives the child with it.
    field(
        &right,
        "mutation($id:String!){update_work_item(id:$id,name:\"Child renamed apart\"){id}}",
        json!({"id":child}),
        "update_work_item",
    )
    .await;
    field(
        &right,
        "mutation($id:String!){update_work_item(id:$id,description:\"Edited apart\"){id}}",
        json!({"id":module}),
        "update_work_item",
    )
    .await;
    for _ in 0..2 {
        let local = feed.next().await;
        assert_eq!(local["event_kind"], "work_item.changed");
        assert_eq!(local["payload"]["membershipChanged"], false, "{local}");
    }
    let archived = field(
        &left,
        "mutation($id:String!){update_work_item(id:$id,is_archived:true){id isArchived}}",
        json!({"id":module}),
        "update_work_item",
    )
    .await;
    assert_eq!(archived["isArchived"], true);
    assert_eq!(row(&right, &module).await["isArchived"], false);

    let mut link = BoardLink::new();
    sync(&left, &right, &mut link).await;
    // The receiving Mac's facts must say the archive moved each item out of
    // the collections it was listed in, as the authoring Mac's facts do, so
    // Studio refetches those lists instead of only the rows.
    let mut received = std::collections::BTreeMap::new();
    while received.len() < 2 {
        let remote = feed.next().await;
        assert_eq!(remote["event_kind"], "work_item.changed");
        let id = uuid::Uuid::parse_str(remote["work_item_id"].as_str().unwrap()).unwrap();
        received.insert(id, remote["payload"].clone());
    }
    for id in [&module, &child] {
        let payload = &received[&uuid::Uuid::parse_str(id).unwrap()];
        assert_eq!(payload["isArchived"], true, "{payload}");
        assert_eq!(payload["membershipChanged"], true, "{payload}");
    }
    // The left Mac receives only plain field edits, which move nothing out
    // of a list: its facts must not force Studio to refetch collections.
    let mut edited = std::collections::BTreeSet::new();
    while edited.len() < 2 {
        let fact = left_feed.next().await;
        if fact["event_kind"] != "work_item.changed" || fact["payload"]["changeKind"] != "updated" {
            continue;
        }
        assert_eq!(fact["payload"]["membershipChanged"], false, "{fact}");
        edited.insert(uuid::Uuid::parse_str(fact["work_item_id"].as_str().unwrap()).unwrap());
    }

    for board in [&left, &right] {
        let module_row = row(board, &module).await;
        assert_eq!(
            module_row["isArchived"],
            true,
            "module on {}",
            board.mac_id()
        );
        assert_eq!(module_row["description"], "Edited apart");
        let child_row = row(board, &child).await;
        assert_eq!(child_row["isArchived"], true, "child on {}", board.mac_id());
        assert_eq!(child_row["name"], "Child renamed apart");
    }
    assert_eq!(rows(&left).await, rows(&right).await);

    // Received archive changes are not captured again as new local writes.
    let before = rows(&left).await;
    for _ in 0..3 {
        sync(&left, &right, &mut link).await;
    }
    assert_eq!(rows(&left).await, before);
    assert_eq!(rows(&right).await, before);
}

async fn rows(board: &BoardBackend) -> Vec<Value> {
    let mut rows = field(board, ROWS, json!({}), "worktrackerIssue").await["nodes"]
        .as_array()
        .unwrap()
        .clone();
    rows.sort_by_key(|row| row["id"].as_str().unwrap().to_owned());
    rows
}

async fn row(board: &BoardBackend, id: &str) -> Value {
    rows(board)
        .await
        .into_iter()
        .find(|row| row["id"] == id)
        .unwrap()
}
