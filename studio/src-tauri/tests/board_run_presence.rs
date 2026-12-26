//! Two adopted backends see one safe observation per owned run.

#[path = "common/board_backend/mod.rs"]
pub(crate) mod board_backend;

use board_backend::{BoardBackend, BoardLink};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_runs::{LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices};

const LEFT_RUN: &str = "20bcafa1c0164cf4a4f197a16641ca01";
const RIGHT_RUN: &str = "20bcafa1c0164cf4a4f197a16641ca02";

pub(crate) async fn field(
    board: &BoardBackend,
    query: &str,
    variables: Value,
    name: &str,
) -> Value {
    let response = board.graphql(query, variables).await;
    assert!(response["errors"].is_null(), "{response}");
    response["data"][name].clone()
}

pub(crate) async fn exchange(left: &BoardBackend, right: &BoardBackend) {
    let mut link = BoardLink::new();
    let (mut a, mut b) = link.restore();
    let left_events = left.events();
    let right_events = right.events();
    tokio::try_join!(
        ticketry_board_sync::synchronize(left.database(), &left_events, right.mac_id(), &mut a),
        ticketry_board_sync::synchronize(right.database(), &right_events, left.mac_id(), &mut b),
    )
    .unwrap();
    link.cut().await;
}

pub(crate) async fn holdings(board: &BoardBackend, project: &Value) -> Vec<Value> {
    field(
        board,
        "query($id:String!){agent_run_holdings(project_id:$id){
            agent_run_id task_id module_id scope state agent launch_model launch_state workflow_chat
            provider_session_id host board_location{mac_id person_id person_name mac_name
                source_run_id remote last_known t3_environment_id t3_thread_id}
        }}",
        json!({"id":project}),
        "agent_run_holdings",
    )
    .await
    .as_array()
    .unwrap()
    .clone()
}

async fn seed_run(board: &BoardBackend, task: &str, id: &str, workflow: bool) {
    // Stand in for a committed provider launch in a fixture with no T3 host.
    board
        .database()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO agent_runs (
            id, issue_id, scope, host, agent, launch_model, launch_state, status, started_at,
            lifecycle_state, lifecycle_updated_at, workflow_chat, cwd, provider_session_id,
            t3_environment_id, t3_thread_id
        ) VALUES (?, ?, 'task', 't3_thread', 'codex', 'fixture-model', 'Ideas',
            'running', '2026-12-10 01:00:00', 'working', '2026-12-10 01:00:00',
            ?, '/Private/fixture-only', 'local-provider-only', 't3-environment', 't3-thread')",
            [id.into(), task.into(), workflow.into()],
        ))
        .await
        .unwrap();
}

async fn prepare_added_chat(board: &BoardBackend, project: &str, task: &str) {
    RunsServices::new(board.database().clone())
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: "20bcafa1c0164cf4a4f197a16641ca03".into(),
                agent_run_id: RIGHT_RUN.into(),
                automation_attempt_id: None,
                request_id: "added-chat-fixture".into(),
                project_id: project.into(),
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
}

/// Mina's Mini and Jo's Book on one Board, with a module and a ticket in it.
pub(crate) struct PairedBoards {
    pub left: BoardBackend,
    pub right: BoardBackend,
    pub project: Value,
    pub module: String,
    pub task: String,
}

pub(crate) async fn paired_boards() -> PairedBoards {
    let left = BoardBackend::start(1000).await;
    let catalogue = left
        .graphql(
            "{worktrackerProject{nodes{id}} worktrackerIssuetype{nodes{id level}}}",
            json!({}),
        )
        .await;
    assert!(catalogue["errors"].is_null(), "{catalogue}");
    let project = catalogue["data"]["worktrackerProject"]["nodes"][0]["id"].clone();
    let kinds = catalogue["data"]["worktrackerIssuetype"]["nodes"]
        .as_array()
        .unwrap();
    let module_kind = &kinds.iter().find(|kind| kind["level"] == "module").unwrap()["id"];
    let task_kind = field(&left,
        r#"mutation($p:String!){worktrackerIssuetypeCreateOne(data:{projectId:$p,name:"Run presence task",level:"task"}){id}}"#,
        json!({"p":project}), "worktrackerIssuetypeCreateOne",
    ).await["id"].clone();
    let module = field(&left,
        r#"mutation($p:String!,$kind:String!){create_work_item(project_id:$p,issue_type_id:$kind,name:"Runs"){id}}"#,
        json!({"p":project,"kind":module_kind}), "create_work_item",
    ).await["id"].clone();
    let task = field(&left,
        r#"mutation($p:String!,$m:String!,$kind:String!){create_work_item(project_id:$p,parent_id:$m,issue_type_id:$kind,name:"Paired presence"){id}}"#,
        json!({"p":project,"m":module,"kind":task_kind}), "create_work_item",
    ).await["id"].as_str().unwrap().replace('-', "");

    let right = BoardBackend::joined_from(&left, 2000).await;
    left.install_sync(&[&right]).await;
    ticketry_settings::assign_board_person(
        left.database(),
        "Mini",
        ticketry_settings::BoardPersonChoice::new_person("Mina"),
    )
    .await
    .unwrap();
    ticketry_settings::assign_board_person(
        right.database(),
        "Book",
        ticketry_settings::BoardPersonChoice::new_person("Jo"),
    )
    .await
    .unwrap();
    PairedBoards {
        left,
        right,
        project,
        module: module.as_str().unwrap().replace('-', ""),
        task,
    }
}

#[tokio::test]
async fn observes_the_owner_and_pushes_a_freshness_change_without_copying_run_rows() {
    let PairedBoards {
        left,
        mut right,
        project,
        task,
        ..
    } = paired_boards().await;
    let project = &project;

    seed_run(&left, &task, LEFT_RUN, true).await;
    exchange(&left, &right).await;
    let [remote]: [Value; 1] = holdings(&right, project).await.try_into().unwrap();
    assert_eq!(remote["board_location"]["source_run_id"], LEFT_RUN);
    assert_eq!(remote["board_location"]["person_name"], "Mina");
    let mina = ticketry_settings::local_board_actor(left.database())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(remote["board_location"]["person_id"], mina.person_id);
    assert_eq!(remote["board_location"]["mac_name"], "Mini");
    assert_eq!(remote["board_location"]["last_known"], false);
    assert_eq!(remote["board_location"]["t3_thread_id"], "t3-thread");
    assert_eq!(remote["agent"], "codex");
    assert_eq!(remote["launch_model"], "fixture-model");
    assert_eq!(remote["launch_state"], "Ideas");
    assert_eq!(remote["workflow_chat"], true);
    assert!(remote["provider_session_id"].is_null());
    assert!(right
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT id FROM agent_runs WHERE id = ?",
            [LEFT_RUN.into()],
        ))
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        ticketry_runs::remote_workflow_mac(right.database(), &task)
            .await
            .unwrap()
            .as_deref(),
        Some("Mini"),
    );

    prepare_added_chat(&right, project.as_str().unwrap(), &task).await;
    let own = holdings(&right, project)
        .await
        .into_iter()
        .find(|run| run["agent_run_id"] == RIGHT_RUN)
        .unwrap();
    assert_eq!(own["workflow_chat"], false);
    assert_eq!(own["board_location"]["person_name"], "Jo");
    exchange(&left, &right).await;
    assert_eq!(holdings(&left, project).await.len(), 2);
    assert_eq!(holdings(&right, project).await.len(), 2);

    let project_id = project.as_str().unwrap();
    {
        let mut feed = right.status(project_id, None);
        let snapshot = feed.next().await;
        assert_eq!(snapshot["__typename"], "RunStatusSnapshot");
        assert_eq!(snapshot["runs"].as_array().unwrap().len(), 2);
        assert_eq!(feed.next().await["__typename"], "RunStatusCaughtUp");

        ticketry_runs::RunsServices::new(left.database().clone())
            .lifecycle()
            .apply_lifecycle_fact(ticketry_runs::LifecycleFact {
                agent_run_id: LEFT_RUN.into(),
                kind: "awaiting_input".into(),
                occurred_at: "2026-12-10T01:02:00Z".into(),
                provider_session_id: None,
            })
            .await
            .unwrap();
        exchange(&left, &right).await;
        let changed = feed.next().await;
        assert_eq!(changed["event_kind"], "agent_run.lifecycle");
        assert_eq!(changed["payload"]["run"]["state"], "needs_input");
        assert_eq!(
            changed["payload"]["run"]["agent_run_id"],
            remote["agent_run_id"]
        );

        ticketry_board_sync::mark_peer_unreachable(
            right.database(),
            &right.events(),
            left.mac_id(),
        )
        .await
        .unwrap();
        let updated = feed.next().await;
        let payload = &updated["payload"];
        assert_eq!(payload["run"]["agent_run_id"], remote["agent_run_id"]);
        assert_eq!(payload["run"]["board_location"]["last_known"], true);
        assert_eq!(payload["run"]["state"], "needs_input");
        assert!(!payload.to_string().contains("/Private/"));
        assert!(!payload.to_string().contains("local-provider-only"));
    }

    right.restart().await;
    let remote_id = remote["agent_run_id"].as_str().unwrap();
    let restored = holdings(&right, project).await;
    assert!(restored
        .iter()
        .any(|run| run["agent_run_id"] == remote_id && run["state"] == "needs_input"));
    exchange(&left, &right).await;
    assert!(holdings(&right, project).await.iter().any(
        |run| run["agent_run_id"] == remote_id && run["board_location"]["last_known"] == false
    ));
}
