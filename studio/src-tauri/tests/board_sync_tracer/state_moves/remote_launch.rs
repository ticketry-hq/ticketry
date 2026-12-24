use super::*;
use sea_orm::{ConnectionTrait, DbBackend, EntityTrait, Statement};
use ticketry_agent_execution::{
    BoardLaunchAccepted, BoardLaunchDestination, BoardLaunchRefusal, BoardLaunchRequest,
    LocalProviderSignIn,
};
use ticketry_runs::RunHostKind;
use ticketry_terminal::TerminalLaunchBoundary;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct DestinationSignIn(bool);

#[async_trait::async_trait]
impl LocalProviderSignIn for DestinationSignIn {
    async fn usable(&self, provider: &str, _profile: Option<&str>) -> bool {
        self.0 && provider == "codex"
    }

    async fn offers(
        &self,
        provider: &str,
        _account: Option<&ticketry_settings::LaunchAccount>,
        model: &str,
    ) -> bool {
        self.0 && provider == "codex" && model != "not-here"
    }
}

async fn send(
    origin: &BoardBackend,
    destination: &BoardLaunchDestination<'_>,
    message: &BoardLaunchRequest,
) -> Result<BoardLaunchAccepted, BoardLaunchRefusal> {
    let (mut outbound, mut inbound) = tokio::io::duplex(4096);
    outbound
        .write_all(&serde_json::to_vec(message).unwrap())
        .await
        .unwrap();
    outbound.shutdown().await.unwrap();
    let mut bytes = Vec::new();
    inbound.read_to_end(&mut bytes).await.unwrap();
    // The fake connector binds the authenticated Mac outside the serialized request.
    destination
        .receive(origin.mac_id(), serde_json::from_slice(&bytes).unwrap())
        .await
}

async fn expire_launch_leases(board: &BoardBackend) {
    board.database().execute_unprepared(
        "UPDATE runs_launch_effects SET lease_expires_at = '1970-01-01T00:00:00Z' WHERE state = 'leased'",
    ).await.unwrap();
}

#[tokio::test]
async fn authenticates_the_person_launches_locally_and_replays_the_lost_answer() {
    let mut board = MoveBoard::start().await;
    let initiator = ticketry_settings::assign_board_person(
        board.left.database(),
        "Desk Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    let owner = ticketry_settings::assign_board_person(
        board.right.database(),
        "Travel Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();

    // The destination has a different Personal provider selection.
    field(
        &board.right,
        r#"mutation {update_provider_catalog(activated_providers:["claude"],codex_profiles:[],default_provider:"claude"){global_default{provider}}}"#,
        json!({}), "update_provider_catalog",
    ).await;
    field(
        &board.left,
        r#"mutation {update_provider_catalog(activated_providers:["codex"],codex_profiles:[],default_provider:"codex"){global_default{provider}}}"#,
        json!({}), "update_provider_catalog",
    ).await;
    // Keep the launch policy for Review without queuing a second, local
    // workflow auto-start when this fixture moves the ticket there.
    let binding = field(
        &board.right,
        r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Review this ticket.",auto_start:false){autoStart}}"#,
        json!({"t":board.kind,"s":board.review,"r":revision(&board.right, &board.kind).await}),
        "upsert_issue_type_launch_binding",
    ).await;
    assert_eq!(binding["autoStart"], false);
    board.move_on(&board.right, &board.review).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;

    let runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let launch = TerminalLaunchService::new(board.right.database().clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(board.right.database().clone(), runtime.clone());
    let destination = BoardLaunchDestination::new(
        board.right.database(),
        &launch,
        &cleanup,
        &DestinationSignIn(true),
    );
    let request = BoardLaunchRequest {
        request_id: "e5102b96-b315-45fa-b3ae-8cfbc146632f".into(),
        work_item_id: board.id.as_str().unwrap().into(),
        person_id: initiator.person_id.clone(),
        host: Some(RunHostKind::Terminal),
        choice: None,
        note: None,
        just_chat: false,
        state_id: None,
    };

    let wrong_person = BoardLaunchRequest {
        person_id: owner.person_id,
        ..request.clone()
    };
    let refusal = send(&board.left, &destination, &wrong_person)
        .await
        .unwrap_err();
    assert_eq!(refusal.code, "remote_launch_person_mismatch");
    assert_eq!(refusal.mac_name, "Travel Mac");
    assert_eq!(
        send(&board.left, &destination, &request)
            .await
            .unwrap_err()
            .code,
        "remote_launch_not_accepted"
    );
    assert!(runtime.events().is_empty());

    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:true){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    let repository = board.right.data_directory().join("repository");
    let hidden_repository = repository.with_file_name("unavailable-repository");
    std::fs::rename(&repository, &hidden_repository).unwrap();
    assert_eq!(
        send(&board.left, &destination, &request)
            .await
            .unwrap_err()
            .code,
        "module_folder_unusable"
    );
    std::fs::rename(&hidden_repository, &repository).unwrap();
    let without_sign_in = BoardLaunchDestination::new(
        board.right.database(),
        &launch,
        &cleanup,
        &DestinationSignIn(false),
    );
    assert_eq!(
        send(&board.left, &without_sign_in, &request)
            .await
            .unwrap_err()
            .code,
        "provider_sign_in_unavailable"
    );
    // A picked model this Mac does not have is refused, never swapped, and an
    // automatic start waits for the ticket's own move to arrive.
    let picked = BoardLaunchRequest {
        choice: Some(ticketry_settings::LaunchChoice {
            provider: "codex".into(),
            account: None,
            model: "not-here".into(),
            reasoning: None,
        }),
        ..request.clone()
    };
    let behind = BoardLaunchRequest {
        state_id: Some("11111111-1111-4111-8111-111111111111".into()),
        ..request.clone()
    };
    for (request, code) in [
        (&picked, "launch_model_unavailable"),
        (&behind, ticketry_agent_execution::REMOTE_LAUNCH_BEHIND),
    ] {
        let refusal = send(&board.left, &destination, request).await.unwrap_err();
        assert_eq!(refusal.code, code);
    }
    assert!(runtime.events().is_empty());

    // Stop after the receipt commits, before the launch effect can be prepared.
    board
        .right
        .database()
        .execute_unprepared(
            "CREATE TRIGGER test_fail_remote_effect BEFORE INSERT ON runs_launch_effects
         BEGIN SELECT RAISE(ABORT, 'test stops before launch effect'); END",
        )
        .await
        .unwrap();
    assert_eq!(
        send(&board.left, &destination, &request)
            .await
            .unwrap_err()
            .code,
        "remote_launch_failed"
    );
    let receipt = board
        .right
        .database()
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT receipt.run_id, receipt.effect_id FROM board_launch_receipts receipt
             JOIN ticketry_launchpolicydecision decision ON decision.idempotency_key = receipt.launch_key
             WHERE decision.caller_scope = 'interactive' AND decision.delivered_at IS NULL",
        ))
        .await
        .unwrap()
        .unwrap();
    let reserved_run: String = receipt.try_get("", "run_id").unwrap();
    let reserved_effect: String = receipt.try_get("", "effect_id").unwrap();
    board
        .right
        .database()
        .execute_unprepared("DROP TRIGGER test_fail_remote_effect")
        .await
        .unwrap();
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:false){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    let report = reconciler(&board.right, &runtime)
        .reconcile_automation(10)
        .await;
    assert_eq!(report.automation_decisions, 0);
    assert!(report.automation_failures.is_empty());
    assert_eq!(
        send(&board.left, &destination, &request)
            .await
            .unwrap_err()
            .code,
        "remote_launch_not_accepted"
    );
    assert!(runtime.events().is_empty());
    assert!(
        ticketry_entities::launch_effect::Entity::find_by_id(reserved_effect.clone())
            .one(board.right.database())
            .await
            .unwrap()
            .is_none()
    );
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:true){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    // Restoring consent alone is not a new authenticated launch request.
    let report = reconciler(&board.right, &runtime)
        .reconcile_automation(10)
        .await;
    assert_eq!(report.automation_decisions, 0);
    assert!(runtime.events().is_empty());

    let stopped = launch
        .clone()
        .stopping_once_at(TerminalLaunchBoundary::EffectClaimed);
    let interrupted = BoardLaunchDestination::new(
        board.right.database(),
        &stopped,
        &cleanup,
        &DestinationSignIn(true),
    );
    assert!(send(&board.left, &interrupted, &request).await.is_err());
    expire_launch_leases(&board.right).await;
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:false){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    assert_eq!(launch.reconcile().await.unwrap().deferred, 1);
    assert!(runtime.events().is_empty());
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:true){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    let first = send(&board.left, &destination, &request).await.unwrap();
    assert_eq!(first.run_id, reserved_run);
    let applied = ticketry_entities::launch_effect::Entity::find_by_id(reserved_effect)
        .one(board.right.database())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(applied.state, "applied");

    assert!(
        ticketry_entities::agent_run::Entity::find_by_id(first.run_id.clone())
            .one(board.left.database())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        ticketry_entities::agent_run::Entity::find_by_id(first.run_id.clone())
            .one(board.right.database())
            .await
            .unwrap()
            .is_some()
    );

    // A request accepted before the switch was turned off has a durable
    // result. Replaying that answer starts nothing further.
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:false){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|entry| entry.starts_with("launch:"))
            .count(),
        1
    );
    drop(launch);
    drop(cleanup);
    board.right.restart().await;
    let restarted_runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let launch =
        TerminalLaunchService::new(board.right.database().clone(), restarted_runtime.clone());
    let cleanup =
        TerminalCleanupService::new(board.right.database().clone(), restarted_runtime.clone());
    let destination = BoardLaunchDestination::new(
        board.right.database(),
        &launch,
        &cleanup,
        &DestinationSignIn(false),
    );
    let replay = send(&board.left, &destination, &request).await.unwrap();
    assert_eq!(first, replay);
    assert_eq!(first.mac_name, "Travel Mac");
    assert!(restarted_runtime.events().is_empty());
    let changed = BoardLaunchRequest {
        host: Some(RunHostKind::T3Thread),
        ..request
    };
    assert_eq!(
        send(&board.left, &destination, &changed)
            .await
            .unwrap_err()
            .code,
        "remote_launch_request_conflict"
    );

    sync(&board.left, &board.right, &mut link).await;
    let observations = field(
        &board.left,
        "query($p:String!){agent_run_holdings(project_id:$p){agent host board_location{person_name mac_name source_run_id remote}}}",
        json!({"p":board.project}), "agent_run_holdings",
    ).await;
    let received = observations
        .as_array()
        .unwrap()
        .iter()
        .find(|run| run["board_location"]["source_run_id"] == first.run_id)
        .unwrap();
    assert_eq!(received["agent"], "codex");
    assert_eq!(received["board_location"]["person_name"], "Mina");
    assert_eq!(received["board_location"]["mac_name"], "Travel Mac");
    assert_eq!(received["board_location"]["remote"], true);

    assert!(
        !ticketry_settings::accepts_remote_launches(board.left.database())
            .await
            .unwrap()
    );
    let local_runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let launch = TerminalLaunchService::new(board.left.database().clone(), local_runtime.clone());
    let cleanup = TerminalCleanupService::new(board.left.database().clone(), local_runtime.clone());
    let local = ticketry_agent_execution::launch_run_item(
        board.left.database(),
        &launch,
        &cleanup,
        ticketry_agent_execution::RunItemRequest {
            issue_id: board.id.as_str().unwrap().into(),
            host: Some(RunHostKind::Terminal),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_ne!(local.agent_run_id, first.run_id);
    assert_eq!(
        local_runtime
            .events()
            .iter()
            .filter(|entry| entry.starts_with("launch:"))
            .count(),
        1
    );
    assert!(restarted_runtime.events().is_empty());

    let next = BoardLaunchRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        host: Some(RunHostKind::Terminal),
        ..changed
    };
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:true){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    let launch =
        TerminalLaunchService::new(board.right.database().clone(), restarted_runtime.clone());
    let stopped = launch
        .clone()
        .stopping_once_at(TerminalLaunchBoundary::EffectClaimed);
    let cleanup =
        TerminalCleanupService::new(board.right.database().clone(), restarted_runtime.clone());
    let destination = BoardLaunchDestination::new(
        board.right.database(),
        &stopped,
        &cleanup,
        &DestinationSignIn(true),
    );
    assert_eq!(
        send(&board.left, &destination, &next)
            .await
            .unwrap_err()
            .code,
        "remote_launch_failed"
    );
    ticketry_work_management::remove_board_mac(board.right.database(), board.left.mac_id())
        .await
        .unwrap();
    expire_launch_leases(&board.right).await;
    let report = reconciler(&board.right, &restarted_runtime)
        .reconcile_automation(10)
        .await;
    assert_eq!(report.automation_decisions, 0);
    assert_eq!(launch.reconcile().await.unwrap().settled_failures, 1);
    let row = board.right.database().query_one_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT run.ended_at FROM runs_launch_effects effect
         JOIN agent_runs run ON run.id = effect.agent_run_id
         WHERE effect.state = 'failed' AND effect.last_error_code = 'remote_launch_peer_unavailable'",
    )).await.unwrap().unwrap();
    assert!(row
        .try_get::<Option<String>>("", "ended_at")
        .unwrap()
        .is_some());
    let retried = launch.reconcile().await.unwrap();
    assert_eq!(retried.deferred, 0);
    assert_eq!(retried.settled_failures, 0);
    assert_eq!(
        send(&board.left, &destination, &next)
            .await
            .unwrap_err()
            .code,
        "remote_launch_peer_unavailable"
    );
    assert!(restarted_runtime.events().is_empty());
}

#[tokio::test]
async fn refuses_core_pipeline_before_recording_a_remote_launch() {
    // Stage pipelines are a core capability; the Pocock edition refuses the
    // binding itself, so there is no pipeline to carry across the link.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let board = MoveBoard::start().await;
    let source = ticketry_settings::assign_board_person(
        board.left.database(),
        "Desk Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    ticketry_settings::assign_board_person(
        board.right.database(),
        "Travel Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;
    board.move_on(&board.right, &board.review).await;
    field(
        &board.right,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:true,handoff:false,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.review,"b":board.waiting,"r":revision(&board.right, &board.kind).await}),
        "create_issue_type_transition",
    ).await;
    field(
        &board.right,
        "mutation($t:String!,$s:String!,$r:Int!,$pipeline:Json){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,pipeline:$pipeline){id}}",
        json!({
            "t": board.kind,
            "s": board.review,
            "r": revision(&board.right, &board.kind).await,
            "pipeline": {
                "version": 1,
                "success_state_id": board.waiting,
                "steps": [{"kind": "agent", "name": "Review", "prompt": "Review this ticket."}]
            }
        }),
        "upsert_issue_type_launch_binding",
    ).await;
    field(
        &board.right,
        "mutation {update_remote_launch_setting(enabled:true){value}}",
        json!({}),
        "update_remote_launch_setting",
    )
    .await;
    let runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let launch = TerminalLaunchService::new(board.right.database().clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(board.right.database().clone(), runtime.clone());
    let destination = BoardLaunchDestination::new(
        board.right.database(),
        &launch,
        &cleanup,
        &DestinationSignIn(true),
    );
    let refusal = send(
        &board.left,
        &destination,
        &BoardLaunchRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            work_item_id: board.id.as_str().unwrap().into(),
            person_id: source.person_id,
            host: Some(RunHostKind::Terminal),
            choice: None,
            note: None,
            just_chat: false,
            state_id: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(refusal.code, "remote_launch_pipeline_unsupported");
    assert_eq!(refusal.mac_name, "Travel Mac");
    assert!(runtime.events().is_empty());
    assert!(board
        .right
        .database()
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_launch_receipts",
        ))
        .await
        .unwrap()
        .is_none());
}
