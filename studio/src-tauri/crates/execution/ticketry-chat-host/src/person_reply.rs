//! A person's own message to a live chat run, sent once per key.
//!
//! Unlike an automated follow-up it never waits for the thread to go idle:
//! T3 queues it behind the turn being taken, or starts it at once when there
//! is none. The journal, the key and recovery are those of
//! [`crate::follow_up_delivery`].

use serde_json::json;
use ticketry_launch::{Delivery, RunHostError};

use crate::chat_endpoint::ChatEndpoint;
use crate::follow_up_delivery::{refused, KeyedMessage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::{dispatch_message, OrchestrationCommand};
use crate::thread_projection::{read_projection, ProjectionRead};

impl ChatRunHost {
    pub(crate) async fn reply_keyed(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        if let Some(delivery) = self.recorded_delivery(agent_run_id, key).await? {
            return Ok(delivery);
        }
        let endpoint = self.checked_endpoint().await?;
        let thread_id = self.live_thread(agent_run_id).await?;
        // A chat still being created would be refused by T3 and spend the
        // key; refused here, the same send can be tried again.
        match read_projection(endpoint.origin(), &endpoint.bearer_token(), &thread_id).await {
            ProjectionRead::Present(_) => {}
            ProjectionRead::Missing => {
                return Err(refused("The chat server does not have this chat."));
            }
            ProjectionRead::Unreachable => return Err(RunHostError::Unavailable),
        }
        let message = KeyedMessage::new(&thread_id, text, person_message);
        self.send_keyed(&endpoint, agent_run_id, thread_id, message, key)
            .await
    }
}

/// `message.dispatch` as T3's own phone app sends one: queued behind an active
/// turn, and (from a phone) releasing a queue an earlier stop left on hold,
/// where a message from the server would be held too.
fn person_message(
    command_id: &str,
    thread_id: &str,
    message_id: &str,
    text: &str,
) -> OrchestrationCommand {
    let mut command = dispatch_message(command_id, thread_id, message_id, text);
    command.payload["creationSource"] = json!("mobile");
    command.payload["dispatchMode"] = json!({"type": "queue_after_active"});
    command
}

#[cfg(test)]
#[path = "person_reply_tests.rs"]
mod tests;
