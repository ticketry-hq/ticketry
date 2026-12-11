use super::*;
use crate::{
    board_thread_handoff::tests::{connection, projection_for},
    test_support::FakeServer,
};

#[tokio::test]
async fn rebind_recovers_a_lost_reply_and_keeps_both_checkouts() {
    let destination = FakeServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let expected = BoardThreadLanding {
        worktree_path: directory.path().join("detached"),
        branch: None,
    };
    let tracked = BoardThreadLanding {
        worktree_path: directory.path().join("tracked"),
        branch: Some("ticket".into()),
    };
    std::fs::create_dir(&expected.worktree_path).unwrap();
    std::fs::create_dir(&tracked.worktree_path).unwrap();
    let transfer = BoardThreadTransfer {
        handoff_id: "source-handoff".into(),
        destination_environment_id: "office".into(),
        destination_thread_id: "landed:thread".into(),
    };
    let request = BoardThreadRebind {
        command_id: Uuid::new_v4(),
        transfer: &transfer,
        project_id: "office-project",
        expected: &expected,
        tracked: &tracked,
    };
    let project = |server: &FakeServer, checkout: &BoardThreadLanding| {
        projection_for(
            server,
            json!({
                "id": transfer.destination_thread_id, "projectId": request.project_id,
                "worktreePath": checkout.worktree_path, "branch": checkout.branch,
            }),
        )
    };
    let ledger = Ledger::new(directory.path(), &request).unwrap();
    project(
        &destination,
        &BoardThreadLanding {
            worktree_path: directory.path().join("other-checkout"),
            branch: None,
        },
    );
    assert_eq!(
        execute(&connection(&destination).await, &request, &ledger)
            .await
            .unwrap(),
        BoardThreadRebindOutcome::Refused,
    );

    project(&destination, &expected);
    *destination.state.drop_rpc_reply.lock().unwrap() = Some("orchestration.dispatchCommand");
    assert_eq!(
        execute(&connection(&destination).await, &request, &ledger)
            .await
            .unwrap(),
        BoardThreadRebindOutcome::Pending,
    );
    *destination.state.drop_rpc_reply.lock().unwrap() = None;
    let rpc = connection(&destination).await;
    assert_eq!(
        execute(&rpc, &request, &ledger).await.unwrap(),
        BoardThreadRebindOutcome::Pending
    );
    project(&destination, &tracked);
    assert_eq!(
        execute(&rpc, &request, &ledger).await.unwrap(),
        BoardThreadRebindOutcome::Applied
    );

    let writes: Vec<_> = destination
        .requests()
        .into_iter()
        .filter(|(method, _)| method == "orchestration.dispatchCommand")
        .collect();
    let command: (String, Value) = (
        "orchestration.dispatchCommand".into(),
        json!({
            "type": "thread.metadata.update", "commandId": request.command_id.to_string(),
            "threadId": transfer.destination_thread_id, "expectedBranch": null,
            "expectedWorktreePath": expected.worktree_path, "branch": "ticket",
            "worktreePath": tracked.worktree_path,
        }),
    );
    assert_eq!(writes, vec![command.clone(), command]);
    assert!(expected.worktree_path.is_dir());
    assert!(tracked.worktree_path.is_dir());
}
