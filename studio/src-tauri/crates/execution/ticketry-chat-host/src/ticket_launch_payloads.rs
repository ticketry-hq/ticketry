//! The two payloads of a ticket launch, built from the journalled ids and
//! saved together before anything is sent.

use sea_orm::TransactionTrait;
use serde_json::Value;
use ticketry_launch::{ticket_thread_title, ChatTicket, RunHostError};

use super::TicketSend;
use crate::command_journal::{CommandJournal, PayloadSave};
use crate::launch_send::storage;
use crate::model_selection::ModelSelection;
use crate::orchestration_commands::{create_thread, dispatch_message, CreateThread, RuntimeMode};
use crate::run_tools_preamble::run_tools_preamble;

/// The create and first-message payloads, built from the saved ids.
pub(super) fn payloads(
    send: &TicketSend<'_>,
    ticket: &ChatTicket,
    project: &str,
    selection: &ModelSelection,
    prompt: &str,
) -> (Value, Value) {
    let steps = send.steps;
    let title = ticket_thread_title(&ticket.key, &ticket.name, &ticket.state_name);
    let create = create_thread(&CreateThread {
        command_id: &steps.create.command_id,
        thread_id: &steps.create.thread_id,
        project_id: project,
        title: &title,
        selection,
        runtime_mode: RuntimeMode::Auto,
        branch: &ticket.branch,
        worktree_path: &send.folder,
        run_server: &send.server,
    });
    let text = format!("{}{prompt}", run_tools_preamble(&send.server));
    let first_message = dispatch_message(
        &steps.first_message.command_id,
        &steps.first_message.thread_id,
        steps
            .first_message
            .message_id
            .as_deref()
            .unwrap_or_default(),
        &text,
    );
    (create.payload, first_message.payload)
}

/// Saves both payloads in one transaction; the worse result wins.
pub(super) async fn save_payloads(
    send: &TicketSend<'_>,
    create: &Value,
    first_message: &Value,
) -> Result<PayloadSave, RunHostError> {
    let transaction = send.host.database.begin().await.map_err(storage)?;
    let mut result = PayloadSave::Saved;
    for (command, payload) in [
        (&send.steps.create, create),
        (&send.steps.first_message, first_message),
    ] {
        let saved = CommandJournal::save_payload_in(
            &transaction,
            &command.command_id,
            &payload.to_string(),
        )
        .await
        .map_err(storage)?;
        match saved {
            PayloadSave::Conflict | PayloadSave::NotPending => {
                transaction.rollback().await.map_err(storage)?;
                return Ok(saved);
            }
            PayloadSave::Unchanged => result = PayloadSave::Unchanged,
            PayloadSave::Saved => {}
        }
    }
    transaction.commit().await.map_err(storage)?;
    Ok(result)
}
