//! Ending a Work Item's live runs on both hosts before a next agent starts.
//!
//! Terminal incumbents are the task's open session rows, ended by the
//! terminal cleanup service as before. Chat incumbents are the task's chat
//! runs whose standing is not Ended (`chat_run_standing`): each is ended with
//! a workflow-decision fact, then its host must confirm the T3 work stopped
//! (D-12). A live one with no chat host installed is refused before anything
//! is recorded, so every attempt refuses it alike until a person ends it.
//! Nothing here decides between handoff and replacement (ADR 0013); runs are
//! ended one at a time.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use ticketry_entities::agent_run;
use ticketry_launch::{ChatHostSlot, RunHostError};
use ticketry_runs::{end_chat_run, work_item_id_forms, EndOfLifeOrigin, RunHostKind};
use ticketry_terminal::{CleanupCause, TerminalCleanupService};

use super::chat_run_standing::chat_run_standing;
use super::handoff;

/// Why a Work Item's previous run is not known to have ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RunEndingError {
    /// The run's host could not confirm its work stopped.
    Unconfirmed { run: String, host: RunHostKind },
    /// A live chat run, and no chat host installed to stop it. Nothing was
    /// recorded; a person's End (which needs no host) lets the next one in.
    NoChatHost { run: String },
    /// Ending the run failed outright.
    Failed { run: String, message: String },
}

impl RunEndingError {
    /// The settled failure code: chat wording for a chat run, else the
    /// terminal code people already know.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Unconfirmed {
                host: RunHostKind::T3Thread,
                ..
            } => "previous_run_unconfirmed",
            Self::NoChatHost { .. } => "chat_host_unavailable",
            _ => "previous_agent_not_ended",
        }
    }

    pub(crate) fn detail(&self) -> String {
        match self {
            Self::Unconfirmed { run, .. } => format!("{run}: cleanup unconfirmed"),
            Self::NoChatHost { run } => format!("{run}: live, no chat host installed"),
            Self::Failed { run, message } => format!("{run}: {message}"),
        }
    }
}

/// Ends every live run of `work_item_id` on both hosts, `except_run` aside,
/// and returns only once each one is confirmed ended.
pub(crate) async fn end_live_runs(
    database: &DatabaseConnection,
    cleanup: &TerminalCleanupService,
    chat: &ChatHostSlot,
    work_item_id: &str,
    except_run: Option<&str>,
) -> Result<(), RunEndingError> {
    let replacement_id = format!("replacement:{work_item_id}");
    // A live chat run with no host to stop it refuses the whole replacement,
    // and that is known from Ticketry's own rows: decide it before any
    // terminal incumbent is killed, so the refusal leaves every agent live.
    let chat_runs = chat_incumbents(database, chat, work_item_id, except_run).await?;
    if chat.host().is_none() {
        if let Some(run) = chat_runs.first() {
            return Err(RunEndingError::NoChatHost {
                run: run.id.clone(),
            });
        }
    }
    // A failed verified kill marks the row cleanup-pending. Replacement retry
    // must see that row again so it can finish the same cleanup effect.
    let sessions = handoff::task_sessions(database, work_item_id, true)
        .await
        .map_err(|error| failed("", error))?;
    for session in sessions {
        if except_run == Some(session.agent_run_id.as_str()) {
            continue;
        }
        cleanup
            .cleanup(
                &session.agent_run_id,
                CleanupCause::Explicit,
                &replacement_id,
            )
            .await
            .map_err(|error| RunEndingError::Failed {
                run: session.agent_run_id.clone(),
                message: error.code_str().to_owned(),
            })?;
    }
    for run in chat_runs {
        end_chat(database, chat, &run).await?;
    }
    Ok(())
}

/// The task's chat runs whose standing is not Ended: live ones, and ended
/// ones the installed host says are still ending. With no host installed an
/// ended run counts as Ended (`chat_run_standing`), so only live ones count.
async fn chat_incumbents(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    work_item_id: &str,
    except_run: Option<&str>,
) -> Result<Vec<agent_run::Model>, RunEndingError> {
    let runs = agent_run::Entity::find()
        .filter(agent_run::Column::Host.eq(RunHostKind::T3Thread.as_str()))
        .filter(agent_run::Column::Scope.eq("task"))
        .filter(agent_run::Column::IssueId.is_in(work_item_id_forms(work_item_id)))
        .order_by_asc(agent_run::Column::StartedAt)
        .all(database)
        .await
        .map_err(|error| failed("", error))?;
    let mut incumbents = Vec::new();
    for run in runs {
        if except_run == Some(run.id.as_str()) {
            continue;
        }
        if !chat_run_standing(chat, &run).await.is_ended() {
            incumbents.push(run);
        }
    }
    Ok(incumbents)
}

/// Records the end (a no-op on an ended run), then waits for the host to
/// confirm the run's T3 work stopped. With no host installed only a live run
/// gets here, and it is refused before its end is recorded: recording it
/// would turn this refusal into the fact that lets the next attempt pass.
async fn end_chat(
    database: &DatabaseConnection,
    chat: &ChatHostSlot,
    run: &agent_run::Model,
) -> Result<(), RunEndingError> {
    let Some(host) = chat.host() else {
        return Err(RunEndingError::NoChatHost {
            run: run.id.clone(),
        });
    };
    let run = run.id.as_str();
    end_chat_run(database, run, EndOfLifeOrigin::WorkflowDecision, None)
        .await
        .map_err(|error| failed(run, error))?;
    let unconfirmed = || RunEndingError::Unconfirmed {
        run: run.to_owned(),
        host: RunHostKind::T3Thread,
    };
    match host.end_and_confirm(run).await {
        Ok(()) => Ok(()),
        Err(RunHostError::Storage { message }) => Err(RunEndingError::Failed {
            run: run.to_owned(),
            message,
        }),
        Err(_) => Err(unconfirmed()),
    }
}

fn failed(run: &str, error: impl std::fmt::Display) -> RunEndingError {
    RunEndingError::Failed {
        run: run.to_owned(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unconfirmed_chat_run_carries_the_chat_code() {
        let chat = RunEndingError::Unconfirmed {
            run: "run-1".into(),
            host: RunHostKind::T3Thread,
        };
        let terminal = RunEndingError::Failed {
            run: "run-2".into(),
            message: "terminal_cleanup_failed".into(),
        };
        assert_eq!(chat.code(), "previous_run_unconfirmed");
        assert_eq!(terminal.code(), "previous_agent_not_ended");
        assert_eq!(terminal.detail(), "run-2: terminal_cleanup_failed");
        let no_host = RunEndingError::NoChatHost {
            run: "run-3".into(),
        };
        assert_eq!(no_host.code(), "chat_host_unavailable");
    }
}
