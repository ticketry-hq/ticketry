//! CDN-3667: two production board backends in one process.

#[path = "common/board_backend/mod.rs"]
mod board_backend;

use board_backend::{BoardBackend, BoardLink};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const BOARD: &str =
    "{ worktrackerProject { nodes { id } } worktrackerIssuetype { nodes { id level } } }";
const CREATE: &str = r#"
mutation CreateModule($project: String!, $kind: String!, $name: String!) {
  create_work_item(project_id: $project, issue_type_id: $kind, name: $name) { id name }
}
"#;
const READ: &str = "{ worktrackerIssue { nodes { id name } } }";

#[tokio::test]
async fn independent_boards_use_public_graphql_and_keep_data_across_restart() {
    let (mut left, right) = tokio::join!(BoardBackend::start(2000), BoardBackend::start(1000));
    assert_ne!(left.data_directory(), right.data_directory());
    assert_ne!(left.mac_id(), right.mac_id());
    assert!(left.data_directory().join("state.db").is_file());
    assert!(right.data_directory().join("state.db").is_file());

    left.set_clock_millis(4000).await;
    assert_eq!(left.clock_millis().await, 4000);
    assert_eq!(right.clock_millis().await, 1000);

    let (left_project, left_kind) = catalogue(&left).await;
    let (right_project, right_kind) = catalogue(&right).await;
    assert_ne!(left_project, right_project);
    let mut left_feed = left.status(&left_project, None);
    let mut right_feed = right.status(&right_project, None);
    let snapshot = left_feed.next().await;
    assert_eq!(snapshot["__typename"], "RunStatusSnapshot");
    assert_same_identity(&snapshot["project_id"], &left_project);
    let left_ready = left_feed.next().await;
    assert_eq!(left_ready["__typename"], "RunStatusCaughtUp");
    let snapshot = right_feed.next().await;
    assert_eq!(snapshot["__typename"], "RunStatusSnapshot");
    assert_same_identity(&snapshot["project_id"], &right_project);
    assert_eq!(right_feed.next().await["__typename"], "RunStatusCaughtUp");

    let mut link = BoardLink::new();
    let (mut left_socket, mut right_socket) = link.restore();
    exchange(&mut left_socket, &mut right_socket, &[0, 42, 255]).await;
    exchange(&mut right_socket, &mut left_socket, &[255, 0, 13]).await;
    link.cut().await;
    assert_eq!(left_socket.read(&mut [0]).await.unwrap(), 0);
    assert_eq!(right_socket.read(&mut [0]).await.unwrap(), 0);
    assert!(left_socket.write_all(b"offline").await.is_err());
    assert!(right_socket.write_all(b"offline").await.is_err());

    let left_module = create_module(&left, &left_project, &left_kind, "Left only").await;
    let right_module = create_module(&right, &right_project, &right_kind, "Right only").await;
    let left_event = left_feed.next().await;
    assert_eq!(left_event["event_kind"], "work_item.changed");
    assert_same_identity(&left_event["project_id"], &left_project);
    assert_same_identity(
        &left_event["work_item_id"],
        left_module["id"].as_str().unwrap(),
    );
    let right_event = right_feed.next().await;
    assert_eq!(right_event["event_kind"], "work_item.changed");
    assert_same_identity(&right_event["project_id"], &right_project);
    assert_same_identity(
        &right_event["work_item_id"],
        right_module["id"].as_str().unwrap(),
    );

    let (mut left_socket, mut right_socket) = link.restore();
    exchange(&mut left_socket, &mut right_socket, b"restored").await;
    exchange(&mut right_socket, &mut left_socket, b"connected").await;
    assert_board_has_only(&left, &left_module).await;
    assert_board_has_only(&right, &right_module).await;

    drop(left_feed);
    left.restart().await;
    assert_eq!(left.clock_millis().await, 4000);
    assert_board_has_only(&left, &left_module).await;
    assert_board_has_only(&right, &right_module).await;
    let mut replay = left.status(&left_project, Some(left_ready["cursor"].as_i64().unwrap()));
    assert_eq!(replay.next().await["__typename"], "RunStatusSnapshot");
    assert_eq!(replay.next().await["event_id"], left_event["event_id"]);
    assert_eq!(replay.next().await["__typename"], "RunStatusCaughtUp");
}

#[tokio::test]
async fn paired_baseline_keeps_board_rows_with_an_independent_clock() {
    let source = BoardBackend::start(3000).await;
    let (project, kind) = catalogue(&source).await;
    let shared = create_module(&source, &project, &kind, "Shared before pairing").await;

    let paired = BoardBackend::joined_from(&source, 1000).await;
    assert_ne!(source.mac_id(), paired.mac_id());
    assert_eq!(source.clock_millis().await, 3000);
    assert_eq!(paired.clock_millis().await, 1000);
    assert_eq!(catalogue(&paired).await, (project.clone(), kind.clone()));
    assert_board_has_only(&paired, &shared).await;

    create_module(&paired, &project, &kind, "Paired only").await;
    assert_board_has_only(&source, &shared).await;
}

fn assert_same_identity(actual: &Value, expected: &str) {
    assert_eq!(
        uuid::Uuid::parse_str(actual.as_str().expect("a status identity")).unwrap(),
        uuid::Uuid::parse_str(expected).unwrap(),
    );
}

async fn catalogue(board: &BoardBackend) -> (String, String) {
    let response = board.graphql(BOARD, json!({})).await;
    assert!(response["errors"].is_null(), "{response}");
    let project = response["data"]["worktrackerProject"]["nodes"][0]["id"]
        .as_str()
        .expect("an installation project");
    let module_kind = response["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .expect("the default issue types")
        .iter()
        .find(|kind| kind["level"] == "module")
        .expect("a module issue type");
    (
        project.to_owned(),
        module_kind["id"].as_str().unwrap().to_owned(),
    )
}

async fn create_module(board: &BoardBackend, project: &str, kind: &str, name: &str) -> Value {
    let response = board
        .graphql(
            CREATE,
            json!({ "project": project, "kind": kind, "name": name }),
        )
        .await;
    assert!(response["errors"].is_null(), "{response}");
    let module = &response["data"]["create_work_item"];
    assert_eq!(module["name"], name);
    module.clone()
}

async fn assert_board_has_only(board: &BoardBackend, module: &Value) {
    let response = board.graphql(READ, json!({})).await;
    assert!(response["errors"].is_null(), "{response}");
    assert_eq!(
        response["data"]["worktrackerIssue"]["nodes"],
        json!([module])
    );
}

async fn exchange(writer: &mut DuplexStream, reader: &mut DuplexStream, bytes: &[u8]) {
    let mut received = vec![0; bytes.len()];
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        writer.write_all(bytes).await.unwrap();
        reader.read_exact(&mut received).await.unwrap();
    })
    .await
    .expect("the board link delivers bytes in both directions");
    assert_eq!(received, bytes);
}
