//! Replays chat follow-ups and interrupts that have no recorded answer:
//! accepted when T3 already holds the message, else resent with their saved
//! command id. Ticket launch steps are left to the ticket path.

use serde_json::Value;

use super::{log, ChatLaunchRecovery, RecoveryPass};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CommandJournal, CommandKind};
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_threads::{has_ended, on_other_environment};
use crate::thread_projection::{read_projection, ProjectionRead};

impl ChatLaunchRecovery {
    /// Follow-ups and interrupts with no answer: accepted when T3 holds the
    /// message, else resent with their saved command id.
    pub(super) async fn replay_follow_ups(
        &self,
        endpoint: &SupervisedEndpoint,
        pass: &mut RecoveryPass,
    ) {
        let database = &self.host.database;
        let runs = match CommandJournal::runs_with_pending_follow_ups(database).await {
            Ok(runs) => runs,
            Err(error) => return log("follow-ups", error),
        };
        let bearer = endpoint.bearer_token();
        for run in runs {
            if on_other_environment(database, endpoint.environment_id(), &run).await {
                continue;
            }
            let Ok(commands) = CommandJournal::pending_for_run(database, &run).await else {
                continue;
            };
            let Ok(ended) = has_ended(database, &run).await else {
                continue;
            };
            let mut connection = None;
            for command in commands
                .iter()
                .filter(|c| c.kind != CommandKind::LaunchThread && c.launch_step == 0)
            {
                if ended && command.kind == CommandKind::DispatchMessage {
                    // A follow-up for an ended run is never delivered; a
                    // pending interrupt is still resent, it only stops work.
                    let _ = CommandJournal::mark_rejected(
                        database,
                        &command.command_id,
                        "The chat run ended.",
                    )
                    .await;
                    continue;
                }
                if command.kind == CommandKind::DispatchMessage {
                    let read =
                        read_projection(endpoint.origin(), &bearer, &command.thread_id).await;
                    let held = match &read {
                        ProjectionRead::Present(projection) => command
                            .message_id
                            .as_deref()
                            .is_some_and(|id| projection.holds_message(id)),
                        ProjectionRead::Missing => false,
                        ProjectionRead::Unreachable => break,
                    };
                    if held {
                        if CommandJournal::mark_accepted(database, &command.command_id, None)
                            .await
                            .unwrap_or(false)
                        {
                            pass.follow_ups += 1;
                        }
                        continue;
                    }
                }
                let Some(payload) = command
                    .payload
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                else {
                    let _ = CommandJournal::mark_rejected(
                        database,
                        &command.command_id,
                        "no saved payload to resend",
                    )
                    .await;
                    continue;
                };
                if connection.is_none() {
                    connection = RpcConnection::open(endpoint.origin(), &bearer).await.ok();
                }
                let Some(open) = connection.as_ref() else {
                    break;
                };
                let settled = match open.call(DISPATCH_COMMAND, payload).await {
                    Ok(reply) => {
                        let sequence = reply.get("sequence").and_then(Value::as_i64);
                        CommandJournal::mark_accepted(database, &command.command_id, sequence).await
                    }
                    Err(RpcError::Rejected { message, .. }) => {
                        CommandJournal::mark_rejected(database, &command.command_id, &message).await
                    }
                    Err(_) => break,
                };
                if settled.unwrap_or(false) {
                    pass.follow_ups += 1;
                }
            }
        }
    }
}
