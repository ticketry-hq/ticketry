use std::path::Path;

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_runs::{
    BoardChatMove, FreshBoardChatMove, LaunchIntent, PrepareLaunchRequest, RunHostKind,
    RunSnapshot, RunsServices,
};
use ticketry_settings::{assign_board_person, BoardPersonChoice};

use super::chat_move_receipts::{endpoint, row, seed_chat, DESTINATION_RUN, SOURCE_RUN};
use super::{baseline, sync, BoardBackend, BoardLink};

#[tokio::test]
async fn fresh_move_projects_the_exact_source_role_from_its_first_run_observation() {
    for workflow_chat in [true, false] {
        let (source, issue_id, project_id) = baseline().await;
        let destination = BoardBackend::joined_from(&source, 1200).await;
        source.install_sync(&[&destination]).await;
        for (board, name) in [(&source, "Asha"), (&destination, "Jo")] {
            assign_board_person(board.database(), name, BoardPersonChoice::new_person(name))
                .await
                .unwrap();
        }

        let movement = BoardChatMove {
            operation_id: uuid::Uuid::new_v4(),
            issue_id: issue_id.clone(),
            source: endpoint(&source, SOURCE_RUN, "original-thread"),
            destination: endpoint(&destination, DESTINATION_RUN, ""),
            workflow_chat,
        };
        seed_chat(&source, &issue_id, &movement.source, workflow_chat).await;
        sync(&source, &destination, &mut BoardLink::new()).await;

        let person = ticketry_settings::local_board_actor(destination.database())
            .await
            .unwrap()
            .unwrap();
        let checkout = "/synthetic/move-worktree";
        let request = PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: Some(movement.destination.environment_id.clone()),
                effect_id: uuid::Uuid::new_v4().to_string(),
                agent_run_id: movement.destination.run_id.clone(),
                automation_attempt_id: None,
                request_id: uuid::Uuid::new_v4().to_string(),
                project_id,
                issue_id: issue_id.clone(),
                scope: "task".into(),
                provider: Some("codex".into()),
                target_kind: "task".into(),
                target_id: issue_id,
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot {
                cwd: Some(checkout.into()),
                ..Default::default()
            },
        };
        let runs = RunsServices::new(destination.database().clone());
        let mut wrong = movement.clone();
        wrong.workflow_chat = !workflow_chat;
        let unverified = FreshBoardChatMove {
            movement: &wrong,
            checkout: Path::new(checkout),
            requester_person_id: &person.person_id,
            requires_remote_launch_consent: false,
        };
        assert!(runs
            .effects()
            .prepare_launch_with(request.clone(), &unverified)
            .await
            .is_err());

        let provenance = FreshBoardChatMove {
            movement: &movement,
            ..unverified
        };
        let prepared = runs
            .effects()
            .prepare_launch_with(request.clone(), &provenance)
            .await
            .unwrap();
        assert!(!prepared.reused);
        assert_eq!(
            row(&destination, DESTINATION_RUN).await.workflow_chat,
            workflow_chat
        );

        // Board captures the role when the run is inserted, before a thread
        // or start receipt is available, and sends that role to the peer.
        assert_eq!(
            observed_role(&destination, &destination).await,
            workflow_chat
        );
        sync(&source, &destination, &mut BoardLink::new()).await;
        assert_eq!(observed_role(&source, &destination).await, workflow_chat);

        let replay = runs
            .effects()
            .prepare_launch_with(request, &provenance)
            .await
            .unwrap();
        assert!(replay.reused);
        assert_eq!(replay.effect.agent_run_id, prepared.effect.agent_run_id);
        assert_eq!(
            row(&destination, DESTINATION_RUN).await.workflow_chat,
            workflow_chat
        );
        simulate_legacy_projection(&destination, &movement).await;
        sync(&source, &destination, &mut BoardLink::new()).await;
        assert_eq!(observed_role(&source, &destination).await, !workflow_chat);

        ticketry_board_sync::refresh_after_migrations(destination.database())
            .await
            .unwrap();
        assert_eq!(
            observed_role(&destination, &destination).await,
            workflow_chat
        );
        sync(&source, &destination, &mut BoardLink::new()).await;
        assert_eq!(observed_role(&source, &destination).await, workflow_chat);
    }
}

async fn observed_role(observer: &BoardBackend, owner: &BoardBackend) -> bool {
    observer
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT workflow_chat FROM board_run_presence WHERE board_mac_id = ? AND run_id = ?",
            [owner.mac_id().into(), DESTINATION_RUN.into()],
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "workflow_chat")
        .unwrap()
}

async fn simulate_legacy_projection(destination: &BoardBackend, movement: &BoardChatMove) {
    let db = destination.database();
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE agent_runs SET t3_environment_id = ?, t3_thread_id = 'fresh-thread' WHERE id = ?",
        [
            movement.destination.environment_id.as_str().into(),
            DESTINATION_RUN.into(),
        ],
    ))
    .await
    .unwrap();
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_chat_move_receipts SET phase = 'settled', destination_thread_id = 'fresh-thread'
         WHERE operation_id = ?",
        [movement.operation_id.to_string().into()],
    ))
    .await
    .unwrap();
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_run_presence SET workflow_chat = ? WHERE board_mac_id = ? AND run_id = ?",
        [
            (!movement.workflow_chat).into(),
            destination.mac_id().into(),
            DESTINATION_RUN.into(),
        ],
    ))
    .await
    .unwrap();
}
