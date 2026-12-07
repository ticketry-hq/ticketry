//! Interrupting a thread's active T3 runs, each as a journaled command.

use sea_orm::DatabaseConnection;

use crate::command_journal::{digest, CommandJournal, CommandKind, JournaledCommand};
use crate::launch_participant::mint_id;
use crate::orchestration_commands::interrupt_run;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::thread_projection::ThreadProjection;

/// What interrupting a thread's runs proved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Interrupted {
    /// No run of the thread is active, or every active one accepted the stop.
    Settled { last_command: Option<String> },
    /// An interrupt got no answer; the next pass looks again.
    Unconfirmed,
}

/// Sends `run.interrupt` for every active run in `projection`, journaling each
/// command before it is sent.
pub(crate) async fn interrupt_active_runs(
    database: &DatabaseConnection,
    connection: &RpcConnection,
    agent_run_id: &str,
    thread_id: &str,
    projection: &ThreadProjection,
    reason: &str,
) -> Result<Interrupted, sea_orm::DbErr> {
    let mut last_command = None;
    for run in projection.active_runs() {
        let command_id = mint_id("ticketry-interrupt");
        let command = interrupt_run(&command_id, thread_id, &run.id, reason);
        let payload = command.payload.to_string();
        CommandJournal::record_in(
            database,
            &JournaledCommand {
                command_id: command_id.clone(),
                agent_run_id: agent_run_id.to_owned(),
                kind: CommandKind::InterruptRun,
                thread_id: thread_id.to_owned(),
                message_id: None,
                payload_digest: digest(&[&payload]),
                payload: Some(payload),
                state: "pending".to_owned(),
                launch_step: 0,
            },
        )
        .await?;
        match connection.call(command.tag, command.payload).await {
            Ok(_) => {
                CommandJournal::mark_accepted(database, &command_id, None).await?;
            }
            Err(RpcError::Rejected { message, .. }) => {
                // The run ended before the stop arrived; nothing is active.
                CommandJournal::mark_rejected(database, &command_id, &message).await?;
            }
            Err(_) => return Ok(Interrupted::Unconfirmed),
        }
        last_command = Some(command_id);
    }
    Ok(Interrupted::Settled { last_command })
}
