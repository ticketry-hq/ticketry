//! The run an earlier ask of the same name already reached.
//!
//! A phone asks again when an answer was lost on the way. A launch that is
//! under way or done is that answer; one that failed is not, and says so
//! again, because nothing will ever come of its run.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use ticketry_entities::{agent_run, launch_effect};
use ticketry_launch::CreateTerminalSession;
use ticketry_runs::RunHostKind;

use super::launched_run::LaunchedRun;

/// The run of launch attempt `attempt_id`, over or not; `None` when that ask
/// never reached one, and the first ask's refusal when its launch failed.
pub(super) async fn recorded_launch(
    database: &DatabaseConnection,
    attempt_id: &str,
) -> Result<Option<LaunchedRun>, String> {
    let run_id = CreateTerminalSession::run_id_for_request(attempt_id);
    let Some(run) = agent_run::Entity::find_by_id(run_id)
        .one(database)
        .await
        .map_err(|error| error.to_string())?
    else {
        return Ok(None);
    };
    let host = RunHostKind::parse(&run.host).unwrap_or(RunHostKind::Terminal);
    let failed = launch_effect::Entity::find()
        .filter(launch_effect::Column::AgentRunId.eq(&run.id))
        .filter(launch_effect::Column::State.is_in(["failed", "cleanup_pending"]))
        .one(database)
        .await
        .map_err(|error| error.to_string())?
        .is_some();
    if failed {
        return Err(match host {
            RunHostKind::T3Thread => "chat_launch_rejected",
            RunHostKind::Terminal => "terminal_launch_conflict",
        }
        .to_owned());
    }
    Ok(Some(LaunchedRun {
        agent_run_id: run.id,
        provider: run.agent,
        host,
    }))
}

/// The launch effect is leased, applied or failed: an earlier call with the
/// same name got there first, so [`recorded_launch`] has the answer.
pub(super) fn another_call_holds_the_launch(code: &str) -> bool {
    matches!(code, "terminal_launch_conflict" | "terminal_launch_busy")
}
