use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_entities::agent_run;
use ticketry_runs::{
    board_chat_move_receipt, close_chat_run, finish_source_board_chat_move,
    prepare_board_chat_continuation, publish_board_chat_continuation, BoardChatMove,
    BoardChatMoveEndpoint, RunAuthority, RunsPersistenceErrorCode, RunsServices, TerminalFact,
    TerminalOutcome,
};
use ticketry_settings::{assign_board_person, BoardPersonChoice};

use super::{baseline, sync, BoardBackend, BoardLink};

// Replicated run-presence keys use the same UUID form as allocated chat runs.
pub(super) const SOURCE_RUN: &str = "20bcafa1c0164cf4a4f197a16641ca01";
pub(super) const DESTINATION_RUN: &str = "20bcafa1c0164cf4a4f197a16641ca02";
const UNRELATED_RUN: &str = "20bcafa1c0164cf4a4f197a16641ca03";

#[tokio::test]
async fn confirmed_chat_move_retires_only_the_source_and_preserves_its_readable_history() {
    let (source, issue_id, _) = baseline().await;
    let destination = BoardBackend::joined_from(&source, 1200).await;
    source.install_sync(&[&destination]).await;
    assign_board_person(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Asha"),
    )
    .await
    .unwrap();
    assign_board_person(
        destination.database(),
        "Destination",
        BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();

    let movement = BoardChatMove {
        operation_id: uuid::Uuid::new_v4(),
        issue_id,
        source: endpoint(&source, SOURCE_RUN, "source-thread"),
        destination: endpoint(&destination, DESTINATION_RUN, "landed-thread"),
        workflow_chat: true,
    };
    let unrelated = endpoint(&source, UNRELATED_RUN, "another-thread");
    seed_chat(&source, &movement.issue_id, &movement.source, true).await;
    seed_chat(&source, &movement.issue_id, &unrelated, false).await;
    sync(&source, &destination, &mut BoardLink::new()).await;
    for (board, peer) in [(&source, &destination), (&destination, &source)] {
        assert!(
            ticketry_settings::board_actor_for_mac(board.database(), peer.mac_id())
                .await
                .unwrap()
                .is_some(),
            "the live Move requires committed membership for both Macs",
        );
    }

    let person = ticketry_settings::local_board_actor(source.database())
        .await
        .unwrap()
        .unwrap();
    let requester = (person.mac_id.as_str(), person.person_id.as_str());

    let mut wrong = movement.clone();
    wrong.source.thread_id = "other-thread".into();
    assert!(
        finish_source_board_chat_move(source.database(), &wrong, requester, true)
            .await
            .is_err()
    );
    assert!(
        finish_source_board_chat_move(destination.database(), &movement, requester, true)
            .await
            .is_err()
    );
    assert!(row(&source, &movement.source.run_id)
        .await
        .ended_at
        .is_none());
    assert!(
        board_chat_move_receipt(source.database(), movement.operation_id)
            .await
            .unwrap()
            .is_none()
    );

    let worktree = std::path::Path::new("/synthetic/move-worktree");
    let mut wrong_role = movement.clone();
    wrong_role.workflow_chat = false;
    assert!(
        prepare_board_chat_continuation(destination.database(), &wrong_role, worktree)
            .await
            .is_err()
    );
    prepare_board_chat_continuation(destination.database(), &movement, worktree)
        .await
        .unwrap();
    prepare_board_chat_continuation(destination.database(), &movement, worktree)
        .await
        .unwrap();
    let pending = row(&destination, &movement.destination.run_id).await;
    assert_eq!(pending.scope, "board_move_pending");
    assert!(pending.ended_at.is_some());
    assert!(
        board_chat_move_receipt(destination.database(), movement.operation_id)
            .await
            .unwrap()
            .is_none()
    );
    let authority = RunAuthority::new(destination.database().clone());
    let grant = authority
        .issue_for_prepared_board_move(
            &movement.destination.run_id,
            ["terminate_current_run".to_owned()],
        )
        .await
        .unwrap();
    assert!(authority
        .authenticate_claimed_run(Some(&grant), &movement.destination.run_id)
        .await
        .is_err());
    assert!(
        publish_board_chat_continuation(destination.database(), &movement)
            .await
            .is_err()
    );
    destination
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO t3_run_servers (agent_run_id, server_name, registered_at)
         VALUES (?, 'synthetic-move-server', '2026-12-10T12:00:00Z')",
            [movement.destination.run_id.clone().into()],
        ))
        .await
        .unwrap();
    publish_board_chat_continuation(destination.database(), &movement)
        .await
        .unwrap();
    publish_board_chat_continuation(destination.database(), &movement)
        .await
        .unwrap();
    assert!(authority
        .authenticate_claimed_run(Some(&grant), &movement.destination.run_id)
        .await
        .is_ok());
    assert_eq!(
        board_chat_move_receipt(destination.database(), movement.operation_id)
            .await
            .unwrap(),
        Some(movement.clone()),
    );
    let continued = row(&destination, &movement.destination.run_id).await;
    assert!(continued.ended_at.is_none());
    assert!(continued.resumed_from.is_none());
    assert!(continued.workflow_chat);

    finish_source_board_chat_move(source.database(), &movement, requester, true)
        .await
        .unwrap();
    finish_source_board_chat_move(source.database(), &movement, requester, true)
        .await
        .unwrap();
    assert!(
        finish_source_board_chat_move(source.database(), &wrong, requester, true)
            .await
            .is_err()
    );
    let retired = row(&source, &movement.source.run_id).await;
    assert_eq!(retired.status, "moved");
    assert!(retired.ended_at.is_some());
    assert!(retired.closed_at.is_none());
    assert!(retired.resumed_from.is_none());
    assert_eq!(
        retired.t3_thread_id.as_deref(),
        Some(movement.source.thread_id.as_str())
    );
    assert_eq!(row(&source, &unrelated.run_id).await.status, "running");
    let events = source.database().query_all_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT payload FROM runs_status_events WHERE event_kind = 'agent_run.terminal' AND agent_run_id = ?",
        [movement.source.run_id.as_str().into()],
    )).await.unwrap();
    assert_eq!(events.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(&events[0].try_get::<String>("", "payload").unwrap()).unwrap();
    assert_eq!(body["outcome"], "moved");
    assert_eq!(body["state"], "exited");
    let cleanup = source
        .database()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT agent_run_id, state FROM t3_cleanup_journal",
            [],
        ))
        .await
        .unwrap();
    assert_eq!(cleanup.len(), 1);
    assert_eq!(
        cleanup[0].try_get::<String>("", "agent_run_id").unwrap(),
        movement.source.run_id,
    );
    assert_eq!(
        cleanup[0].try_get::<String>("", "state").unwrap(),
        "pending"
    );

    let late = RunsServices::new(source.database().clone())
        .lifecycle()
        .apply_terminal_fact(TerminalFact {
            agent_run_id: movement.source.run_id.clone(),
            outcome: TerminalOutcome::Terminated,
            occurred_at: "2099-01-01T00:00:00Z".into(),
            exit_code: None,
        })
        .await
        .unwrap();
    assert!(!late.applied);
    assert_eq!(row(&source, &movement.source.run_id).await.status, "moved");

    sync(&source, &destination, &mut BoardLink::new()).await;
    let observation = destination
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT state, ended_at FROM board_run_presence WHERE board_mac_id = ? AND run_id = ?",
            [
                source.mac_id().into(),
                movement.source.run_id.as_str().into(),
            ],
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        observation.try_get::<String>("", "state").unwrap(),
        "exited"
    );
    assert!(observation
        .try_get::<Option<String>>("", "ended_at")
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn confirmed_move_preserves_an_independent_close_and_rejects_stale_live_authority() {
    let (source, issue_id, _) = baseline().await;
    let destination = BoardBackend::joined_from(&source, 1200).await;
    source.install_sync(&[&destination]).await;
    for (board, name) in [(&source, "Asha"), (&destination, "Jo")] {
        assign_board_person(board.database(), name, BoardPersonChoice::new_person(name))
            .await
            .unwrap();
    }
    sync(&source, &destination, &mut BoardLink::new()).await;
    let person = ticketry_settings::local_board_actor(source.database())
        .await
        .unwrap()
        .unwrap();
    let requester = (person.mac_id.as_str(), person.person_id.as_str());
    let movement = BoardChatMove {
        operation_id: uuid::Uuid::new_v4(),
        issue_id,
        source: endpoint(&source, SOURCE_RUN, "original-thread"),
        destination: endpoint(&destination, DESTINATION_RUN, "fresh-thread"),
        workflow_chat: true,
    };
    seed_chat(&source, &movement.issue_id, &movement.source, true).await;

    let busy = finish_source_board_chat_move(source.database(), &movement, requester, false)
        .await
        .unwrap_err();
    assert_eq!(
        busy.code(),
        RunsPersistenceErrorCode::PreviousRunUnconfirmed
    );

    assign_board_person(
        source.database(),
        "Source",
        BoardPersonChoice::new_person("Ravi"),
    )
    .await
    .unwrap();
    let changed = finish_source_board_chat_move(source.database(), &movement, requester, false)
        .await
        .unwrap_err();
    assert_eq!(changed.code(), RunsPersistenceErrorCode::Unauthorized);
    assert!(
        board_chat_move_receipt(source.database(), movement.operation_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(row(&source, SOURCE_RUN).await.ended_at.is_none());

    // A normal lifecycle fact and independent Close win the source's outcome.
    RunsServices::new(source.database().clone())
        .lifecycle()
        .apply_terminal_fact(TerminalFact {
            agent_run_id: SOURCE_RUN.into(),
            outcome: TerminalOutcome::Terminated,
            occurred_at: chrono::Utc::now().to_rfc3339(),
            exit_code: None,
        })
        .await
        .unwrap();
    close_chat_run(source.database(), SOURCE_RUN).await.unwrap();
    let ended = row(&source, SOURCE_RUN).await;
    assert!(ended.ended_at.is_some());
    assert!(ended.closed_at.is_some());

    for _ in 0..2 {
        finish_source_board_chat_move(source.database(), &movement, requester, false)
            .await
            .unwrap();
    }
    assert_eq!(
        board_chat_move_receipt(source.database(), movement.operation_id)
            .await
            .unwrap(),
        Some(movement),
    );
    let preserved = row(&source, SOURCE_RUN).await;
    assert_eq!(preserved.status, ended.status);
    assert_eq!(preserved.ended_at, ended.ended_at);
    assert_eq!(preserved.closed_at, ended.closed_at);
    assert!(
        ticketry_runs::chat_cleanup_state(source.database(), SOURCE_RUN)
            .await
            .unwrap()
            .is_none()
    );
}

pub(super) fn endpoint(board: &BoardBackend, id: &str, thread: &str) -> BoardChatMoveEndpoint {
    BoardChatMoveEndpoint {
        mac_id: board.mac_id().into(),
        run_id: id.into(),
        environment_id: format!("{}-t3", board.mac_id()),
        thread_id: thread.into(),
    }
}

pub(super) async fn seed_chat(
    board: &BoardBackend,
    issue: &str,
    endpoint: &BoardChatMoveEndpoint,
    workflow: bool,
) {
    board.database().execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO agent_runs (id, issue_id, status, started_at, scope, host, t3_environment_id, t3_thread_id, workflow_chat)
         VALUES (?, ?, 'running', CURRENT_TIMESTAMP, 'task', 't3_thread', ?, ?, ?)",
        [endpoint.run_id.as_str().into(), issue.replace('-', "").into(), endpoint.environment_id.as_str().into(), endpoint.thread_id.as_str().into(), workflow.into()],
    )).await.unwrap();
}

pub(super) async fn row(board: &BoardBackend, run_id: &str) -> agent_run::Model {
    use sea_orm::EntityTrait;
    agent_run::Entity::find_by_id(run_id)
        .one(board.database())
        .await
        .unwrap()
        .unwrap()
}
