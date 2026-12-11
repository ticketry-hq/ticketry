use super::*;
use crate::{secret::BearerToken, test_support::FakeServer};

fn intent() -> BoardThreadHandoff {
    BoardThreadHandoff {
        operation_id: Uuid::new_v4(),
        source_environment_id: "home".into(),
        source_thread_id: "source:thread".into(),
        destination_environment_id: "office".into(),
        destination_project_id: "office-project".into(),
    }
}

pub(super) fn projection_for(server: &FakeServer, thread: serde_json::Value) {
    server.state.peer_replies.lock().unwrap().insert(
        "orchestration.getThreadProjection",
        json!({"thread": thread}),
    );
}

pub(super) async fn connection(server: &FakeServer) -> RpcConnection {
    RpcConnection::open(&server.origin(), &BearerToken::new("tok-1".into()))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_lost_start_reply_recovers_the_exact_landed_thread_without_sending_again() {
    let source = FakeServer::start().await;
    let destination = FakeServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let intent = intent();
    projection_for(&source, json!({"id": intent.source_thread_id}));
    *source.state.drop_rpc_reply.lock().unwrap() = Some("threadHandoff.start");
    {
        let rpc = connection(&source).await;
        assert_eq!(
            execute(directory.path(), &intent, &rpc).await.unwrap(),
            BoardThreadHandoffOutcome::Pending
        );
    }

    *source.state.drop_rpc_reply.lock().unwrap() = None;
    let rpc = connection(&source).await;
    // No source marker yet. A retry remains pending and sends no second Start.
    assert_eq!(
        execute(directory.path(), &intent, &rpc).await.unwrap(),
        BoardThreadHandoffOutcome::Pending
    );
    projection_for(
        &source,
        json!({
            "id": intent.source_thread_id,
            "handoff": {"state": "departed", "handoffId": "provider-move", "environmentId": "wrong", "threadId": "other"},
        }),
    );
    assert_eq!(
        execute(directory.path(), &intent, &rpc).await.unwrap(),
        BoardThreadHandoffOutcome::Pending
    );
    projection_for(
        &source,
        json!({
            "id": intent.source_thread_id,
            "handoff": {"state": "departed", "handoffId": "provider-move", "environmentId": "office", "threadId": "office:thread"},
        }),
    );
    let expected = BoardThreadHandoffOutcome::Departed(BoardThreadTransfer {
        handoff_id: "provider-move".into(),
        destination_environment_id: "office".into(),
        destination_thread_id: "office:thread".into(),
    });
    assert_eq!(
        execute(directory.path(), &intent, &rpc).await.unwrap(),
        expected
    );
    assert_eq!(
        execute(directory.path(), &intent, &rpc).await.unwrap(),
        expected
    );
    let starts: Vec<_> = source
        .requests()
        .into_iter()
        .filter(|(method, _)| method == "threadHandoff.start")
        .collect();
    assert_eq!(
        starts,
        vec![(
            "threadHandoff.start".into(),
            json!({
                "threadId": "source:thread", "environmentId": "office", "projectId": "office-project",
            })
        )]
    );

    projection_for(
        &destination,
        json!({
            "id": "office:thread", "projectId": "office-project",
            "worktreePath": "/private/tmp/isolated-checkout", "branch": null,
        }),
    );
    let landed = read_thread(&connection(&destination).await, "office:thread")
        .await
        .unwrap();
    assert_eq!(landed.project_id.as_deref(), Some("office-project"));
    assert_eq!(
        landed.worktree_path.as_deref(),
        Some(Path::new("/private/tmp/isolated-checkout"))
    );
    assert_eq!(landed.branch, None);
}

#[tokio::test]
async fn an_in_flight_receipt_fences_competing_and_changed_requests() {
    let source = FakeServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let intent = intent();
    projection_for(&source, json!({"id": intent.source_thread_id}));
    let rpc = connection(&source).await;
    let (left, right) = futures_util::future::join(
        execute(directory.path(), &intent, &rpc),
        execute(directory.path(), &intent, &rpc),
    )
    .await;
    assert_eq!(left.unwrap(), BoardThreadHandoffOutcome::Pending);
    assert_eq!(right.unwrap(), BoardThreadHandoffOutcome::Pending);
    let changed = BoardThreadHandoff {
        destination_project_id: "other".into(),
        ..intent.clone()
    };
    assert!(execute(directory.path(), &changed, &rpc)
        .await
        .unwrap_err()
        .contains("saved request"));
    let competing = BoardThreadHandoff {
        operation_id: Uuid::new_v4(),
        ..intent
    };
    assert!(execute(directory.path(), &competing, &rpc)
        .await
        .unwrap_err()
        .contains("owns its handoff"));
    assert_eq!(
        source
            .requests()
            .iter()
            .filter(|(method, _)| method == "threadHandoff.start")
            .count(),
        1
    );
}
