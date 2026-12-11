//! The MCP `run_now` tool starts beside a ticket's live run (ADR 0016): the
//! Story moves to Implement, a run is added, and the live Workflow chat is
//! left running.

use std::sync::Arc;

use sea_orm::ConnectionTrait;
use serde_json::json;

use super::common::submitted_launch_authority::launch_service;
use super::common::terminal_lifecycle_harness::{
    TerminalLifecycleHarness, MODULE_ID, TASK_ID, TASK_RUN_ID,
};
use super::common::terminal_reconciliation_runtime::ScriptedRuntime;
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_mcp::{McpConfiguration, McpRuntime, SocketClient};

const IMPLEMENT: &str = "00000000000000000000000000008959";
const IMPLEMENTATION: &str = "00000000000000000000000000008957";
const MODEL: &str = "00000000000000000000000000008958";

fn compact(value: &str) -> String {
    value.replace('-', "")
}

/// The harness task becomes a Story in Ideas with a Run Now path to
/// Implement. Its live task run stays live and holds the Workflow role.
async fn seed_run_now(database: &sea_orm::DatabaseConnection, directory: &std::path::Path) {
    let task = compact(TASK_ID);
    database
        .execute_unprepared(&format!(
            r#"
            UPDATE agent_runs SET workflow_chat = 1 WHERE id = '{TASK_RUN_ID}';
            UPDATE worktracker_state SET name='Ideas', "group"='backlog'
                WHERE id=(SELECT state_id FROM worktracker_issue WHERE id='{task}');
            INSERT INTO worktracker_state
                (id,project_id,name,"group",color,sort_order,is_protected,created_at,updated_at)
                SELECT '{IMPLEMENT}', project_id, 'Implement', 'started', '', 98, 0,
                       CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
                FROM worktracker_issue WHERE id='{task}';
            UPDATE worktracker_issuetype SET name='Story', workflow_revision=1
                WHERE id=(SELECT issue_type_id FROM worktracker_issue WHERE id='{task}');
            INSERT INTO worktracker_issuetypetransition
                (issue_type_id,from_state_id,to_state_id,agent_allowed)
                SELECT issue_type_id,state_id,'{IMPLEMENT}',1
                FROM worktracker_issue WHERE id='{task}';
            INSERT INTO worktracker_issuetype
                (id,project_id,name,level,color,sort_order,start_state_id,workflow_revision,
                 is_pathfind,created_at,updated_at)
                SELECT '{IMPLEMENTATION}', project_id, 'Implementation', 'task', '', 3,
                       '{IMPLEMENT}', 1, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
                FROM worktracker_issue WHERE id='{task}';
            INSERT INTO worktracker_agentmodel(id,provider_id,name)
                SELECT '{MODEL}',id,'run-now-model' FROM worktracker_provider WHERE slug='codex';
            INSERT INTO worktracker_launchbinding
                (issue_type_id,state_id,prompt,required_skills,model_id,reasoning_id,
                 auto_start,subtree_run_enabled,created_at,updated_at)
                VALUES ('{IMPLEMENTATION}','{IMPLEMENT}','Implement it.','[]','{MODEL}',NULL,
                        0,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP);
            INSERT OR REPLACE INTO app_settings(scope,"key",value,updated_at)
                VALUES ('host','provider_catalog',
                        '{{"global_default":{{"provider":"codex","model":"run-now-model","reasoning":null}}}}',
                        CURRENT_TIMESTAMP);
            "#
        ))
        .await
        .unwrap();
    std::fs::write(
        directory.join("profiles.json"),
        r#"{"recent_profile_index":0,"profiles":[{"name":"Local","workspace_slug":"terminal-harness"}]}"#,
    )
    .unwrap();
    ticketry_work_management::install_module_links_schema(database)
        .await
        .unwrap();
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(&compact(MODULE_ID), &directory.display().to_string())
        .await
        .unwrap();
}

async fn scalar(database: &sea_orm::DatabaseConnection, sql: String) -> i64 {
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            sql,
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "value")
        .unwrap()
}

#[tokio::test]
async fn mcp_run_now_beside_a_live_workflow_chat_adds_a_run_and_ends_nothing() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed_run_now(&database, harness.data_directory()).await;
    let runtime = Arc::new(ScriptedRuntime::default());
    // The listener owns and serves the harness's composed data directory.
    let ownership = DataDirectoryGuard::acquire(harness.data_directory()).unwrap();
    let mcp = McpRuntime::start_for_test_with_terminal_launch(
        McpConfiguration {
            database_path: harness.data_directory().join("state.db"),
            media_root: harness.data_directory().join("media"),
        },
        &ownership,
        runtime.clone(),
        launch_service(database.clone(), runtime),
    )
    .await
    .unwrap();
    let mut person = SocketClient::connect_global(mcp.socket_path()).await;

    let started = person
        .structured(1, "run_now", json!({"id_or_key": compact(TASK_ID)}))
        .await;

    assert_eq!(started["code"], "run_now_started", "{started:#}");
    assert_eq!(
        started["committed_state"]["name"], "Implement",
        "{started:#}"
    );
    let added = started["run"]["agent_run_id"]
        .as_str()
        .unwrap_or_else(|| panic!("no run: {started:#}"))
        .to_owned();
    assert_ne!(added, TASK_RUN_ID);
    assert_eq!(
        scalar(
            &database,
            format!(
                "SELECT COUNT(*) AS value FROM agent_runs r JOIN agent_terminal_sessions s \
                 ON s.agent_run_id = r.id WHERE r.id = '{TASK_RUN_ID}' AND r.ended_at IS NULL \
                 AND s.terminated_at IS NULL AND s.runtime_cleanup_pending = 0"
            )
        )
        .await,
        1,
        "the live Workflow chat is left running"
    );
    assert_eq!(
        scalar(
            &database,
            format!(
                "SELECT COUNT(*) AS value FROM agent_runs WHERE id = '{}' \
                 AND ended_at IS NULL AND workflow_chat = 0",
                compact(&added)
            )
        )
        .await,
        1,
        "Run Now beside a live Workflow chat adds an Added chat"
    );
    mcp.shutdown().await;
}
