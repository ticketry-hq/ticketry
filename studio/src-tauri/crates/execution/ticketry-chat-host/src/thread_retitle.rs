//! Renaming a live chat run's T3 thread (CDN-3649).
//!
//! The run's thread is read from its run row, as follow-up delivery reads
//! it, and one `thread.metadata.update` goes to the Ready endpoint, built-in
//! or attached, under a freshly minted command id. Setting a title twice is
//! harmless, so nothing is journalled: like run cleanup's
//! `thread.tool-overrides.set`, the command is sent once and its answer is
//! the whole outcome. A run with no live thread on this endpoint sends
//! nothing. A failure is logged with the run and thread ids and returned;
//! it never touches the run, its journal rows or its attempts. A failure to
//! read the run or its journalled create is logged the same way, with the
//! thread `unknown`.
//!
//! Launch preparation names the run's thread before T3 has created it, so a
//! named thread is not yet a live one (CDN-3652). While the run's journalled
//! create (its `launch_thread` command) is pending, a rename sends nothing
//! and [`ChatRunHost::thread_create_pending`] says so, so the caller asks
//! again once the create is accepted; otherwise the create would land later
//! with the launch's title over the rename. A create T3 refused leaves no
//! thread to rename. A run with no journalled create (one recorded before
//! the journal) is taken as live.

use sea_orm::EntityTrait;
use ticketry_entities::agent_run;
use ticketry_launch::RunHostError;
use ticketry_runs::RunHostKind;

use crate::chat_endpoint::ChatEndpoint;
use crate::command_journal::CommandJournal;
use crate::launch_participant::mint_id;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::update_thread_title;
use crate::rpc_connection::RpcError;

/// A chat run that has not ended and has a thread T3 created.
struct LiveThread {
    thread_id: String,
    environment_id: Option<String>,
}

/// Where a chat run's thread stands for a rename.
enum RunThread {
    /// No live chat run, no thread named, or a create T3 refused.
    Absent,
    /// The thread is named on a live run, but its create is not accepted.
    AwaitingCreate { environment_id: Option<String> },
    /// The thread exists.
    Live(LiveThread),
}

impl ChatRunHost {
    /// Renames `agent_run_id`'s thread to `title`; see the module notes.
    pub(crate) async fn retitle_thread(
        &self,
        agent_run_id: &str,
        title: &str,
    ) -> Result<(), RunHostError> {
        // The thread is read with the run, so a failure to read the run or its
        // journalled create has no thread id to log.
        let run_thread = self
            .run_thread(agent_run_id)
            .await
            .inspect_err(|error| eprintln!("{}", rename_failure(agent_run_id, None, error)))?;
        let RunThread::Live(live) = run_thread else {
            return Ok(());
        };
        let thread_id = live.thread_id.as_str();
        let failed = |error: RunHostError| {
            eprintln!("{}", rename_failure(agent_run_id, Some(thread_id), &error));
            error
        };
        let endpoint = self.ready_endpoint().map_err(failed)?;
        if live
            .environment_id
            .as_deref()
            .is_some_and(|environment| environment != endpoint.environment_id())
        {
            // Another chat server's run: this endpoint holds no thread of it.
            eprintln!(
                "[chat-host] thread rename for run {agent_run_id}, thread {thread_id}: \
                 skipped, the run is on another chat server"
            );
            return Ok(());
        }
        let connection = self
            .access
            .open_connection(&endpoint)
            .await
            .map_err(|error| failed(pending(error)))?;
        let command = update_thread_title(&mint_id("ticketry-retitle"), thread_id, title);
        match connection.call(command.tag, command.payload).await {
            Ok(_) => Ok(()),
            Err(RpcError::Rejected { message, .. }) => {
                Err(failed(RunHostError::Rejected { message }))
            }
            // A `Die`: this T3 does not know the command.
            Err(RpcError::Defect) => Err(failed(RunHostError::Rejected {
                message: RpcError::Defect.to_string(),
            })),
            Err(error) => Err(failed(pending(error))),
        }
    }

    /// True while `agent_run_id` is a live chat run whose thread create is
    /// pending on this chat server; see the module notes. A run of another
    /// chat server is never awaited here, since this server will not create
    /// its thread.
    pub(crate) async fn thread_create_pending(
        &self,
        agent_run_id: &str,
    ) -> Result<bool, RunHostError> {
        let RunThread::AwaitingCreate { environment_id } = self.run_thread(agent_run_id).await?
        else {
            return Ok(false);
        };
        Ok(match (environment_id, self.ready_endpoint()) {
            (Some(environment), Ok(endpoint)) => environment == endpoint.environment_id(),
            _ => true,
        })
    }

    /// Where the thread of a chat run that has not ended stands. A terminal
    /// run, an ended run, a run with no thread named, a refused create and
    /// no run at all are [`RunThread::Absent`]. Launch preparation names
    /// the thread before T3 creates it, so a named thread whose journalled
    /// create is pending is [`RunThread::AwaitingCreate`].
    async fn run_thread(&self, agent_run_id: &str) -> Result<RunThread, RunHostError> {
        let run = agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str() && run.ended_at.is_none());
        let Some((thread_id, environment_id)) =
            run.and_then(|run| Some((run.t3_thread_id?, run.t3_environment_id)))
        else {
            return Ok(RunThread::Absent);
        };
        let create = CommandJournal::launch_command(&self.database, agent_run_id)
            .await
            .map_err(storage)?;
        Ok(match create.as_ref().map(|command| command.state.as_str()) {
            Some("pending") => RunThread::AwaitingCreate { environment_id },
            Some("rejected") => RunThread::Absent,
            _ => RunThread::Live(LiveThread {
                thread_id,
                environment_id,
            }),
        })
    }
}

/// The log line for a rename of `agent_run_id`'s thread that failed; a
/// thread not yet read from the run is `unknown`.
pub(crate) fn rename_failure(
    agent_run_id: &str,
    thread_id: Option<&str>,
    error: &RunHostError,
) -> String {
    let thread_id = thread_id.unwrap_or("unknown");
    format!("[chat-host] thread rename for run {agent_run_id}, thread {thread_id}: {error}")
}

#[cfg(test)]
#[path = "thread_retitle_tests.rs"]
pub(crate) mod tests;
