//! Agent Run reads admit chat-host runs without a terminal session, and keep
//! every other run bound exactly as before: to an authorized WorkItem and to a
//! terminal session in this runtime namespace.

use sea_orm::{ConnectionTrait, Database};
use tauri_graphql::GraphQlEndpoint;

const PROJECT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ISSUE: &str = "11111111111111111111111111111111";
/// A WorkItem whose project is not one this reader may see.
const FOREIGN_ISSUE: &str = "22222222222222222222222222222222";

async fn endpoint() -> GraphQlEndpoint {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(&format!(
            r#"
            CREATE TABLE worktracker_project (id TEXT PRIMARY KEY);
            CREATE TABLE worktracker_issue (
                sprint_id char(32) NULL, id TEXT PRIMARY KEY, project_id TEXT NOT NULL, type TEXT NOT NULL,
                issue_type_id TEXT NOT NULL, parent_id TEXT, module_id TEXT, state_id TEXT,
                state_revision INTEGER NOT NULL, name TEXT NOT NULL, sequence_id INTEGER NOT NULL,
                is_archived INTEGER NOT NULL, rank TEXT NOT NULL, description TEXT NOT NULL,
                workspace_tab_order JSON NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL
            );
            CREATE TABLE agent_runs (
                id TEXT PRIMARY KEY, issue_id TEXT NOT NULL, ticket_seq INTEGER, agent TEXT,
                status TEXT NOT NULL, started_at TEXT NOT NULL,
                ended_at TEXT, exit_code INTEGER, error TEXT, cwd TEXT, provider_session_id TEXT,
                lifecycle_state TEXT, lifecycle_updated_at TEXT, design_dir TEXT, resumed_from TEXT,
                scope TEXT NOT NULL, launch_state TEXT, launch_model TEXT,
                initial_prompt TEXT, launch_reasoning TEXT,
                launch_unattended INTEGER NOT NULL DEFAULT 0, attention_reason TEXT,
                conversation_title TEXT, stage_skill_availability TEXT,
                host TEXT NOT NULL DEFAULT 'terminal', t3_environment_id TEXT, t3_thread_id TEXT,
                t3_watch_ordinal INTEGER, t3_watch_sequence INTEGER, t3_outside_activity_at TEXT, closed_at TEXT, closed_by TEXT, reopened_at TEXT
            );
            CREATE TABLE agent_terminal_sessions (
                agent_run_id TEXT PRIMARY KEY, tmux_session_name TEXT NOT NULL, task_id TEXT NOT NULL,
                module_id TEXT NOT NULL, project_id TEXT NOT NULL, created_at TEXT NOT NULL,
                terminated_at TEXT, scope TEXT NOT NULL, doc_rel_path TEXT,
                runtime_cleanup_pending INTEGER NOT NULL, runtime_namespace TEXT,
                output_identity TEXT, output_sequence INTEGER NOT NULL, last_output_at TEXT,
                agent TEXT
            );
            INSERT INTO worktracker_project VALUES ('{PROJECT}');
            INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, state_revision, name,
                sequence_id, is_archived, rank, description, created_at, updated_at)
            VALUES ('{ISSUE}', '{PROJECT}', 'task', 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 1, 'Mine', 1, 0,
                    'A', '', '2026-08-26T00:00:00Z', '2026-08-26T00:00:00Z'),
                   ('{FOREIGN_ISSUE}', 'cccccccccccccccccccccccccccccccc', 'task',
                    'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 1, 'Foreign', 2, 0, 'B', '',
                    '2026-08-26T00:00:00Z', '2026-08-26T00:00:00Z');
            INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, host,
                t3_environment_id, t3_thread_id)
            VALUES ('run-terminal-local', '{ISSUE}', 'codex', 'running', '2026-08-26T00:00:00Z',
                    'task', 'terminal', NULL, NULL),
                   ('run-terminal-foreign-namespace', '{ISSUE}', 'codex', 'running',
                    '2026-08-26T00:01:00Z', 'task', 'terminal', NULL, NULL),
                   ('run-terminal-no-session', '{ISSUE}', 'codex', 'running',
                    '2026-08-26T00:02:00Z', 'task', 'terminal', NULL, NULL),
                   ('run-chat', '{ISSUE}', 'codex', 'running', '2026-08-26T00:03:00Z', 'task',
                    't3_thread', 'env-1', 'thread-1'),
                   ('run-chat-foreign-project', '{FOREIGN_ISSUE}', 'codex', 'running',
                    '2026-08-26T00:04:00Z', 'task', 't3_thread', 'env-1', 'thread-2');
            UPDATE agent_runs SET t3_outside_activity_at = '2026-08-26T01:00:00Z'
            WHERE id IN ('run-chat', 'run-chat-foreign-project');
            "#
        ))
        .await
        .unwrap();
    let namespace = ticketry_terminal::current_runtime_namespace().unwrap();
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_terminal_sessions VALUES
              ('run-terminal-local', 'pt-local', '{ISSUE}', '{ISSUE}', '{PROJECT}',
               '2026-08-26T00:00:00Z', NULL, 'task', NULL, 0, '{namespace}', NULL, 0, NULL, 'codex'),
              ('run-terminal-foreign-namespace', 'pt-foreign', '{ISSUE}', '{ISSUE}', '{PROJECT}',
               '2026-08-26T00:01:00Z', NULL, 'task', NULL, 0, 'other-runtime', NULL, 0, NULL, 'codex');"
        ))
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET ended_at = '2026-08-26T02:00:00Z', status = 'terminated',
                 reopened_at = '2026-08-26T02:10:00Z' WHERE id IN ('run-chat', 'run-chat-foreign-project');
             INSERT INTO agent_runs (id, issue_id, status, started_at, ended_at, scope, host, closed_at)
             VALUES ('run-chat-closed', '{ISSUE}', 'terminated', '2026-08-26T00:05:00Z',
                 '2026-08-26T02:30:00Z', 'task', 't3_thread', '2026-08-26T03:00:00Z');"
        ))
        .await
        .unwrap();
    let foundation = Database::connect("sqlite::memory:").await.unwrap();
    let schema = ticketry_graphql_schema::foundation_schema(
        foundation,
        Some(database),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    GraphQlEndpoint::new(schema)
}

#[tokio::test]
async fn chat_runs_are_readable_without_a_session_and_other_runs_stay_bound() {
    let endpoint = endpoint().await;
    let request = serde_json::json!({
        "query": "query { agentRuns(orderBy: { startedAt: ASC }) { nodes { id host t3ThreadId t3OutsideActivityAt } } }"
    });
    let response: serde_json::Value =
        serde_json::from_str(&endpoint.execute_json(&request.to_string()).await).unwrap();

    assert_eq!(response["errors"], serde_json::Value::Null, "{response:#}");
    assert_eq!(
        response["data"]["agentRuns"]["nodes"],
        serde_json::json!([
            { "id": "run-terminal-local", "host": "terminal", "t3ThreadId": null, "t3OutsideActivityAt": null },
            { "id": "run-chat", "host": "t3_thread", "t3ThreadId": "thread-1", "t3OutsideActivityAt": "2026-08-26T01:00:00Z" },
            { "id": "run-chat-closed", "host": "t3_thread", "t3ThreadId": null, "t3OutsideActivityAt": null }
        ])
    );
}

#[tokio::test]
async fn agent_runs_keep_environment_and_watcher_internals_private() {
    let endpoint = endpoint().await;
    for field in ["t3EnvironmentId", "t3WatchOrdinal", "t3WatchSequence"] {
        let request = serde_json::json!({
            "query": format!("query {{ agentRuns {{ nodes {{ {field} }} }} }}")
        });
        let response: serde_json::Value =
            serde_json::from_str(&endpoint.execute_json(&request.to_string()).await).unwrap();
        assert_ne!(
            response["errors"],
            serde_json::Value::Null,
            "{field} is exposed"
        );
    }
}

#[tokio::test]
async fn the_ticket_chat_query_reads_its_ended_and_closed_sections_with_host_facts() {
    let endpoint = endpoint().await;
    let request = serde_json::json!({
        "query": include_str!("../../src/features/agents/terminal/operations/taskChatRuns.graphql"),
        "variables": {"issueId": ISSUE}
    });
    let result: serde_json::Value =
        serde_json::from_str(&endpoint.execute_json(&request.to_string()).await).unwrap();
    assert_eq!(result["errors"], serde_json::Value::Null, "{result:#}");
    assert_eq!(result["data"]["ended"]["nodes"], serde_json::json!([]));
    let ended = result["data"]["reopened"]["nodes"].as_array().unwrap();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0]["id"], "run-chat");
    assert_eq!(ended[0]["reopenedAt"], "2026-08-26T02:10:00Z");
    assert_eq!(ended[0]["outsideActivityAt"], "2026-08-26T01:00:00Z");
    let closed = result["data"]["closed"]["nodes"].as_array().unwrap();
    assert!(closed.is_empty(), "the closed chat has no T3 thread");
    let latest = result["data"]["latest"]["nodes"].as_array().unwrap();
    assert_eq!(latest.len(), 1);
    assert_eq!(latest[0]["id"], "run-chat-closed");
    assert_eq!(latest[0]["t3ThreadId"], serde_json::Value::Null);
}
