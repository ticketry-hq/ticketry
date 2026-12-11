use super::*;

const SESSIONS: &str = "CREATE TABLE agent_terminal_sessions (
        agent_run_id varchar NOT NULL PRIMARY KEY,
        tmux_session_name varchar NOT NULL,
        task_id varchar NOT NULL,
        module_id varchar NOT NULL,
        project_id varchar NOT NULL,
        created_at varchar NOT NULL,
        terminated_at varchar NULL,
        scope varchar NOT NULL,
        doc_rel_path varchar NULL,
        runtime_cleanup_pending bool NOT NULL DEFAULT 0,
        runtime_namespace varchar(64) NULL,
        output_identity varchar(64) NULL,
        output_sequence bigint NOT NULL DEFAULT 0,
        last_output_at varchar NULL,
        agent varchar NULL
    )";

const TASK: &str = "1fa3c1b1-143b-4ca2-b31a-9b5db0b839c6";

async fn sessions(rows: &str) -> DatabaseConnection {
    let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    sea_orm::ConnectionTrait::execute_unprepared(&database, SESSIONS)
        .await
        .unwrap();
    sea_orm::ConnectionTrait::execute_unprepared(
        &database,
        "CREATE TABLE agent_runs (id varchar PRIMARY KEY, scope varchar NOT NULL, workflow_chat bool NOT NULL)",
    )
    .await
    .unwrap();
    if !rows.is_empty() {
        sea_orm::ConnectionTrait::execute_unprepared(&database, rows)
            .await
            .unwrap();
    }
    database
}

fn row(agent_run_id: &str, terminated: bool, cleanup: bool, agent: &str) -> String {
    let session_name = ticketry_terminal::PersistedSessionName::for_agent_run(agent_run_id)
        .unwrap()
        .into_string();
    format!(
        "INSERT INTO agent_terminal_sessions VALUES ('{agent_run_id}', '{session_name}', \
         '1fa3c1b1143b4ca2b31a9b5db0b839c6', 'module', 'project', '2026-09-01T00:00:00Z', {}, \
         'task', NULL, {}, NULL, NULL, 0, NULL, '{agent}'); INSERT INTO agent_runs VALUES ('{agent_run_id}', 'task', 1);",
        if terminated {
            "'2026-09-01T01:00:00Z'"
        } else {
            "NULL"
        },
        i32::from(cleanup)
    )
}

/// A work item with nothing open has nothing to continue, so the caller
/// falls back to the fresh launch an unchecked edge would have produced.
#[tokio::test]
async fn a_work_item_with_no_open_session_offers_no_handoff_target() {
    let database = sessions("").await;

    assert!(open_sessions(&database, TASK).await.unwrap().is_empty());
}

/// A terminated session and one queued for runtime cleanup are both gone,
/// whatever their rows still say.
#[tokio::test]
async fn closed_and_cleanup_pending_sessions_are_not_handoff_targets() {
    let database = sessions(&format!(
        "{}{}",
        row("terminated", true, false, "claude"),
        row("cleanup", false, true, "claude")
    ))
    .await;

    assert!(open_sessions(&database, TASK).await.unwrap().is_empty());
}

/// The newest open session wins: an agent that moves its own ticket must
/// be handed the destination in the session it is running in.
#[tokio::test]
async fn the_newest_open_input_capable_session_is_the_handoff_target() {
    let database = sessions(&format!(
        "{}{}",
        row("older", false, false, "claude"),
        row("newer", false, false, "claude")
            .replace("2026-09-01T00:00:00Z", "2026-09-02T00:00:00Z")
    ))
    .await;

    let candidates = open_sessions(&database, TASK).await.unwrap();

    assert_eq!(
        candidates.first().map(|live| live.agent_run_id.as_str()),
        Some("newer")
    );
}

#[test]
fn a_session_without_a_known_provider_is_not_a_handoff_target() {
    assert!(live_agent(None, "run".to_owned()).is_none());
    assert!(live_agent(Some("not-a-provider"), "run".to_owned()).is_none());
}

#[test]
fn a_provider_with_a_ready_composer_marker_is_a_handoff_target() {
    let live = live_agent(Some("claude"), "run".to_owned()).expect("claude is input capable");

    assert_eq!(live.agent_run_id, "run");
    assert_eq!(live.provider, Provider::Claude);
}

#[test]
fn work_item_identities_are_compacted_to_the_session_storage_form() {
    assert_eq!(
        compact("1fa3c1b1-143b-4ca2-b31a-9b5db0b839c6"),
        "1fa3c1b1143b4ca2b31a9b5db0b839c6"
    );
}

#[tokio::test]
async fn run_lookup_selects_only_the_named_open_input_capable_session() {
    let database = sessions(&format!(
        "{}{}{}{}{}",
        row("selected", false, false, "claude"),
        row("other", false, false, "claude"),
        row("terminated", true, false, "claude"),
        row("cleanup", false, true, "claude"),
        row("unknown", false, false, "not-a-provider"),
    ))
    .await;
    let live = for_agent_run(&database, "selected").await.unwrap().unwrap();
    assert_eq!(live.agent_run_id, "selected");
    for excluded in ["missing", "terminated", "cleanup", "unknown"] {
        assert!(for_agent_run(&database, excluded).await.unwrap().is_none());
    }
}
