use std::{path::Path, process::Command, sync::Arc};

use serde_json::json;
use ticketry_agent_execution::ExecutionReconciliationService;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{load_by_identity, LaunchPolicyResolver};

use super::{
    baseline, relationships, sync, ticket_history::history, whole_board::field, BoardBackend,
    BoardLink, Value,
};

#[path = "../common/terminal_reconciliation_runtime.rs"]
mod terminal_runtime;

#[tokio::test]
async fn an_offline_move_ignores_the_peers_edge_change_and_launches_only_on_its_author() {
    let mut board = MoveBoard::start().await;
    let mut link = BoardLink::new();

    field(
        &board.right,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){delete_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,workflow_revision:$r)}",
        json!({"t":board.kind,"a":board.queue,"b":board.review,"r":revision(&board.right, &board.kind).await}),
        "delete_issue_type_transition",
    ).await;
    let rejected = board
        .right
        .graphql(MOVE, board.move_values(&board.review))
        .await;
    assert!(rejected["errors"].is_array(), "{rejected}");
    let authored_revision = revision(&board.left, &board.kind).await;
    board.move_on(&board.left, &board.review).await;
    sync(&board.left, &board.right, &mut link).await;
    board.left.restart().await;

    let left_runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let right_runtime = Arc::new(terminal_runtime::ScriptedRuntime::default());
    let left = reconciler(&board.left, &left_runtime);
    let right = reconciler(&board.right, &right_runtime);
    for service in [&right, &left, &left, &right] {
        let report = Box::pin(service.reconcile_automation(16)).await;
        assert!(
            report.automation_failures.is_empty(),
            "{:?}",
            report.automation_failures
        );
    }
    let events = left_runtime.events();
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(events[0].starts_with("launch:"), "{events:?}");
    assert!(right_runtime.events().is_empty());

    for backend in [&board.left, &board.right] {
        assert_eq!(board.current_state(backend).await, board.review);
        let bindings = field(
            backend,
            "query($t:String!,$s:String!){worktrackerLaunchbinding(filters:{issueTypeId:{eq:$t},stateId:{eq:$s}}){nodes{id}}}",
            json!({"t":board.kind,"s":board.review}),
            "worktrackerLaunchbinding",
        )
        .await;
        assert_eq!(bindings["nodes"], json!([]));
        let moves = board.authored_moves(backend).await;
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0]["winningMacId"], board.left.mac_id());
        assert_eq!(moves[0]["winningValue"], "Board move review");
    }

    let occurrence = board.authored_moves(&board.left).await;
    let occurrence_id = occurrence[0]["id"].as_str().unwrap();
    let decision = load_by_identity(board.left.database(), "auto_start", occurrence_id)
        .await
        .unwrap()
        .expect("the author resolves its committed auto-start");
    assert_eq!(decision.prompt, "Review this ticket.");
    assert_eq!(json!(decision.policy_version), authored_revision);
    assert!(
        load_by_identity(board.right.database(), "auto_start", occurrence_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn two_offline_moves_keep_both_authors_and_converge_on_the_later_state() {
    let board = MoveBoard::start().await;
    board.move_on(&board.left, &board.review).await;
    board.move_on(&board.right, &board.waiting).await;
    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;
    sync(&board.left, &board.right, &mut link).await;

    let left_moves = board.authored_moves(&board.left).await;
    assert_eq!(left_moves, board.authored_moves(&board.right).await);
    assert_eq!(left_moves.len(), 2);
    for (backend, label) in [
        (&board.left, "Board move review"),
        (&board.right, "Board move waiting"),
    ] {
        assert_eq!(board.current_state(backend).await, board.waiting);
        assert!(left_moves.iter().any(|entry| {
            entry["winningMacId"] == backend.mac_id() && entry["winningValue"] == label
        }));
    }
}

#[tokio::test]
async fn refuses_remote_workflow_replacement_but_allows_a_move_to_closed() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ticketry_runs::{
        LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices,
    };

    let board = MoveBoard::start().await;
    ticketry_settings::assign_board_person(
        board.left.database(),
        "Office Mac",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    let author = ticketry_settings::assign_board_person(
        board.right.database(),
        "Travel Mac",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    let closed = state(&board.left, &board.project, "Board closed", "completed").await;
    field(
        &board.left,
        "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:true,workflow_revision:$r){id}}",
        json!({"t":board.kind,"a":board.queue,"b":closed,"r":revision(&board.left, &board.kind).await}),
        "create_issue_type_transition",
    ).await;
    let task = board.id.as_str().unwrap();
    RunsServices::new(board.left.database().clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: "eb9f0d61d9254ebfa07ff5a5d7812f2a".into(),
                agent_run_id: "35d8070b8c194f6392191d70805754e9".into(),
                automation_attempt_id: None,
                request_id: "workflow-chat-fixture".into(),
                project_id: board.project.clone(),
                issue_id: task.into(),
                scope: "task".into(),
                provider: Some("codex".into()),
                target_kind: "task".into(),
                target_id: task.into(),
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot::default(),
        })
        .await
        .unwrap();

    let mut link = BoardLink::new();
    sync(&board.left, &board.right, &mut link).await;
    let refused = board
        .right
        .graphql(MOVE, board.move_values(&board.review))
        .await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"], "remote_workflow_chat",
        "{refused}"
    );
    assert!(refused["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("Office Mac"));
    assert_eq!(board.current_state(&board.right).await, board.queue);

    let calls = Arc::new(AtomicUsize::new(0));
    let sent = Arc::clone(&calls);
    let owner = board.left.mac_id().to_owned();
    let ticket_id = task.replace('-', "");
    board
        .right
        .board_workflow_slot()
        .install(move |mac, request| {
            assert_eq!(mac, owner);
            assert_eq!(request.person_id, author.person_id);
            assert_eq!(request.issue_id, ticket_id);
            assert_eq!(request.run_id, "35d8070b8c194f6392191d70805754e9");
            assert_eq!(
                request.action,
                ticketry_work_management::BoardWorkflowAction::End
            );
            sent.fetch_add(1, Ordering::Relaxed);
            async { Ok(ticketry_work_management::BoardWorkflowOutcome::InFlight) }
        });
    let waiting = board
        .right
        .graphql(MOVE, board.move_values(&board.review))
        .await;
    assert_eq!(
        waiting["errors"][0]["extensions"]["code"], "remote_workflow_in_flight",
        "{waiting}"
    );
    assert_eq!(board.current_state(&board.right).await, board.queue);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    board.move_on(&board.right, &closed).await;
    assert_eq!(board.current_state(&board.right).await, closed);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

const MOVE: &str =
    "mutation($id:String!,$state:String!){update_work_item(id:$id,state_id:$state){id}}";

struct MoveBoard {
    left: BoardBackend,
    right: BoardBackend,
    kind: Value,
    project: String,
    id: Value,
    queue: Value,
    review: Value,
    waiting: Value,
}

impl MoveBoard {
    async fn start() -> Self {
        let (left, module, project) = baseline().await;
        let kind = relationships::task_type(&left, &project).await["id"].clone();
        let queue = state(&left, &project, "Board move queue", "unstarted").await;
        let review = state(&left, &project, "Board move review", "started").await;
        let waiting = state(&left, &project, "Board move waiting", "started").await;
        prepare_launch(&left, &module).await;
        field(
            &left,
            "mutation($t:String!,$s:String!,$r:Int!){update_issue_type(id:$t,start_state_id:$s,workflow_revision:$r){id}}",
            json!({"t":kind,"s":queue,"r":revision(&left, &kind).await}),
            "update_issue_type",
        ).await;
        for destination in [&review, &waiting] {
            field(
                &left,
                "mutation($t:String!,$a:String!,$b:String!,$r:Int!){create_issue_type_transition(issue_type_id:$t,from_state_id:$a,to_state_id:$b,agent_allowed:false,handoff:false,workflow_revision:$r){id}}",
                json!({"t":kind,"a":queue,"b":destination,"r":revision(&left, &kind).await}),
                "create_issue_type_transition",
            ).await;
        }
        field(
            &left,
            r#"mutation($t:String!,$s:String!,$r:Int!){upsert_issue_type_launch_binding(issue_type_id:$t,state_id:$s,workflow_revision:$r,prompt:"Review this ticket.",auto_start:true){autoStart}}"#,
            json!({"t":kind,"s":review,"r":revision(&left, &kind).await}),
            "upsert_issue_type_launch_binding",
        ).await;
        let id = relationships::task(&left, &module, &project, &kind, "State move test").await;
        let right = BoardBackend::joined_from(&left, 3_000).await;
        prepare_launch(&right, &module).await;
        left.install_sync(&[&right]).await;
        Self {
            left,
            right,
            kind,
            project,
            id,
            queue,
            review,
            waiting,
        }
    }

    fn move_values(&self, state: &Value) -> Value {
        json!({"id": self.id, "state": state})
    }

    async fn move_on(&self, board: &BoardBackend, state: &Value) {
        field(board, MOVE, self.move_values(state), "update_work_item").await;
    }

    async fn current_state(&self, board: &BoardBackend) -> Value {
        field(
            board,
            "query($id:String!){worktrackerIssue(filters:{id:{eq:$id}}){nodes{state{id}}}}",
            json!({"id":self.id}),
            "worktrackerIssue",
        )
        .await["nodes"][0]["state"]["id"]
            .clone()
    }

    async fn authored_moves(&self, board: &BoardBackend) -> Vec<Value> {
        history(board, self.id.as_str().unwrap())
            .await
            .into_iter()
            .filter(|entry| entry["kind"] == "state_move")
            .collect()
    }
}

async fn state(board: &BoardBackend, project: &str, name: &str, group: &str) -> Value {
    field(board,
        "mutation($p:String!,$n:String!,$g:String!){create_state(project_id:$p,name:$n,group:$g){id}}",
        json!({"p":project,"n":name,"g":group}), "create_state").await["id"].clone()
}

async fn revision(board: &BoardBackend, kind: &Value) -> Value {
    field(
        board,
        "query($id:String!){worktrackerIssuetype(filters:{id:{eq:$id}}){nodes{workflowRevision}}}",
        json!({"id":kind}),
        "worktrackerIssuetype",
    )
    .await["nodes"][0]["workflowRevision"]
        .clone()
}

async fn prepare_launch(board: &BoardBackend, module: &str) {
    let folder = board.data_directory().join("repository");
    std::fs::create_dir(&folder).unwrap();
    git(&folder, &["init", "-b", "main"]);
    git(
        &folder,
        &[
            "-c",
            "user.name=Ticketry Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "Seed repository",
        ],
    );
    field(
        board,
        "mutation($m:String!,$path:String!){set_module_link(module_id:$m,link:{path:$path}){path}}",
        json!({"m":module,"path":folder.to_str().unwrap()}),
        "set_module_link",
    )
    .await;
    field(board,
        r#"mutation {update_provider_catalog(activated_providers:["codex"],codex_profiles:[],default_provider:"codex"){global_default{provider}}}"#,
        json!({}), "update_provider_catalog").await;
}

fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn reconciler(
    board: &BoardBackend,
    runtime: &Arc<terminal_runtime::ScriptedRuntime>,
) -> ExecutionReconciliationService {
    let database = board.database();
    ExecutionReconciliationService::with_cleanup(
        database.clone(),
        LaunchPolicyResolver::new(database.clone()),
        TerminalLaunchService::new(database.clone(), runtime.clone()),
        TerminalCleanupService::new(database.clone(), runtime.clone()),
    )
}

#[path = "state_moves/remote_launch.rs"]
mod remote_launch;

#[path = "state_moves/remote_workflow.rs"]
mod remote_workflow;

#[path = "state_moves/offline_close.rs"]
mod offline_close;
