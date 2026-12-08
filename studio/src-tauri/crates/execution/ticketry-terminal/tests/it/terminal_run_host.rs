//! The terminal host answers a run's standing from its session row and
//! lists a Work Item's live runs whichever spelling of its id is asked.

use std::path::Path;

use sea_orm::{ConnectionTrait, Database, DatabaseConnection};
use ticketry_launch::{RunHost, RunHostError, RunStanding};
use ticketry_terminal::TerminalRunHost;

use super::execution_legacy_fixture;

const TASK: &str = "00000000000000000000000000089307";
const TASK_HYPHENATED: &str = "00000000-0000-0000-0000-000000089307";

async fn store(directory: &Path) -> DatabaseConnection {
    execution_legacy_fixture::provision_current(directory).await;
    let database = Database::connect(format!(
        "sqlite:{}?mode=rw",
        directory.join("state.db").display()
    ))
    .await
    .unwrap();
    let mut sql = String::new();
    for (run, terminated, pending) in [
        ("run-live", "NULL", 0),
        ("run-ending", "'2026-08-19T13:00:00Z'", 1),
        ("run-ended", "'2026-08-19T13:00:00Z'", 0),
    ] {
        sql.push_str(&format!(
            "INSERT INTO agent_runs (id,ticket_seq,status,started_at,ended_at,cwd,scope,issue_id,agent) \
             VALUES ('{run}',865,'running','2026-08-19T12:00:00Z',{terminated},'/tmp','task','{TASK}','codex'); \
             INSERT INTO agent_terminal_sessions (agent_run_id,tmux_session_name,task_id,module_id,project_id,created_at,terminated_at,scope,runtime_cleanup_pending,runtime_namespace,output_sequence,last_output_at,agent) \
             VALUES ('{run}','pt-{run}','{TASK}','00000000000000000000000000089305','00000000000000000000000000089301','2026-08-19T12:00:00Z',{terminated},'task',{pending},'ticketry',0,'2026-08-19T12:00:00Z','codex'); "
        ));
    }
    database.execute_unprepared(&sql).await.unwrap();
    database
}

#[tokio::test]
async fn standing_follows_the_session_row() {
    let directory = tempfile::tempdir().unwrap();
    let host = TerminalRunHost::new(store(directory.path()).await);

    assert_eq!(host.standing("run-live").await, Ok(RunStanding::Live));
    assert_eq!(host.standing("run-ending").await, Ok(RunStanding::Ending));
    assert_eq!(host.standing("run-ended").await, Ok(RunStanding::Ended));
    assert_eq!(
        host.standing("no-session").await,
        Err(RunHostError::Unsupported)
    );
}

#[tokio::test]
async fn live_runs_match_both_spellings_of_the_work_item_id() {
    let directory = tempfile::tempdir().unwrap();
    let host = TerminalRunHost::new(store(directory.path()).await);

    for id in [TASK, TASK_HYPHENATED] {
        assert_eq!(host.live_runs(id).await.unwrap(), ["run-live"], "{id}");
    }
}
