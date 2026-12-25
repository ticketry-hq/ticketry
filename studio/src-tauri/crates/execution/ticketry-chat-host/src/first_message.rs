//! What a chat shows of the message that started it.
//!
//! Ticketry writes the prompt of a ticket's agent, and it runs to pages while
//! a person only needs to recognize it. A Conversation starts with a person's
//! own words, sent after the instructions set for every Instant launch: those
//! words are shown whole and by themselves.

use sea_orm::{ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, launch_effect};
use ticketry_launch::instant_request;

use crate::conversation_entries::{message_text, shorten};

/// How much of a generated prompt is shown.
const GENERATED_PROMPT_LENGTH: usize = 600;

/// Who wrote the message that started a run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FirstMessage {
    Generated,
    /// A person did; the launch's policy says where their words start.
    Person {
        policy_reference: Option<String>,
    },
}

impl FirstMessage {
    pub(crate) fn shown(&self, text: &str) -> String {
        match self {
            Self::Generated => shorten(text.trim(), GENERATED_PROMPT_LENGTH),
            // Everything that was sent, when the words cannot be told apart:
            // nothing the person wrote may be missing.
            Self::Person { policy_reference } => {
                message_text(instant_request(text, policy_reference.as_deref()).unwrap_or(text))
            }
        }
    }
}

pub(crate) async fn first_message_of(
    database: &DatabaseConnection,
    run: &agent_run::Model,
) -> Result<FirstMessage, DbErr> {
    if run.scope != "instant" {
        return Ok(FirstMessage::Generated);
    }
    let effect = launch_effect::Entity::find()
        .filter(launch_effect::Column::AgentRunId.eq(&run.id))
        .one(database)
        .await?;
    Ok(FirstMessage::Person {
        policy_reference: effect.and_then(|effect| effect.policy_reference),
    })
}

#[cfg(test)]
#[path = "first_message_tests.rs"]
mod tests;
