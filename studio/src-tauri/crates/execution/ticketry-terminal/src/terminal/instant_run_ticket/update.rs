#![allow(non_snake_case)]

use sea_orm::{DatabaseConnection, EntityTrait};
use seaography::{
    async_graphql::{
        dynamic::{TypeRef, ValueAccessor},
        Context, Error, ErrorExtensions, Result,
    },
    BuilderContext, CustomFields, CustomInputType, SeaResult,
};
use ticketry_entities::agent_run;

use super::close::close_chat_run;
use super::end::end_chat_run;
use super::outside_activity::acknowledge_outside_activity;
use super::rename::rename_conversation;

/// One input field as the caller sent it: `omitted | null | value`.
enum Sent<T> {
    Omitted,
    Null,
    Value(T),
}

impl<T> Sent<T> {
    fn sent(&self) -> bool {
        !matches!(self, Self::Omitted)
    }
}

struct SentString(Sent<String>);
struct SentBool(Sent<bool>);

impl CustomInputType for SentString {
    fn gql_input_type_ref(_: &'static BuilderContext) -> TypeRef {
        TypeRef::named(TypeRef::STRING)
    }

    fn parse_value(
        _: &'static BuilderContext,
        value: Option<ValueAccessor<'_>>,
    ) -> SeaResult<Self> {
        Ok(Self(match value {
            None => Sent::Omitted,
            Some(value) if value.is_null() => Sent::Null,
            Some(value) => Sent::Value(value.string()?.to_owned()),
        }))
    }
}

impl CustomInputType for SentBool {
    fn gql_input_type_ref(_: &'static BuilderContext) -> TypeRef {
        TypeRef::named(TypeRef::BOOLEAN)
    }

    fn parse_value(
        _: &'static BuilderContext,
        value: Option<ValueAccessor<'_>>,
    ) -> SeaResult<Self> {
        Ok(Self(match value {
            None => Sent::Omitted,
            Some(value) if value.is_null() => Sent::Null,
            Some(value) => Sent::Value(value.boolean()?),
        }))
    }
}

/// Exactly one field per call: each is an exclusive patch.
#[derive(CustomInputType)]
#[seaography(input_type_name = "AgentRunUpdateInput")]
struct AgentRunUpdateInput {
    conversationTitle: SentString,
    end: SentBool,
    acknowledgeOutsideActivity: SentBool,
    close: SentBool,
}

struct AgentRunMutations;

#[CustomFields]
impl AgentRunMutations {
    async fn update_agent_run(
        ctx: &Context<'_>,
        id: String,
        input: AgentRunUpdateInput,
    ) -> Result<agent_run::Model> {
        let database = ctx.data::<DatabaseConnection>()?;
        let sent = [
            input.conversationTitle.0.sent(),
            input.end.0.sent(),
            input.acknowledgeOutsideActivity.0.sent(),
            input.close.0.sent(),
        ];
        if sent.iter().filter(|sent| **sent).count() != 1 {
            return Err(invalid_input(
                "Send exactly one of conversationTitle, end, acknowledgeOutsideActivity or close.",
            ));
        }
        match (
            input.conversationTitle.0,
            input.end.0,
            input.acknowledgeOutsideActivity.0,
            input.close.0,
        ) {
            (Sent::Value(title), _, _, _) => rename_conversation(database, &id, &title).await,
            (Sent::Null, _, _, _) => Err(invalid_input("conversationTitle cannot be null.")),
            (_, Sent::Value(true), _, _) => end_chat_run(database, &id).await,
            (_, Sent::Null | Sent::Value(false), _, _) => {
                Err(invalid_input("end accepts only true."))
            }
            (_, _, Sent::Value(true), _) => acknowledge_outside_activity(database, &id).await,
            (_, _, Sent::Null | Sent::Value(false), _) => Err(invalid_input(
                "acknowledgeOutsideActivity accepts only true.",
            )),
            (_, _, _, Sent::Value(true)) => close_chat_run(database, &id).await,
            (_, _, _, _) => Err(invalid_input("close accepts only true.")),
        }
    }
}

pub(crate) fn register(mut builder: seaography::Builder) -> seaography::Builder {
    builder.register_custom_input::<AgentRunUpdateInput>();
    builder.register_custom_mutation::<AgentRunMutations>();
    builder
}

/// The chat run `id`; a run hosted in a terminal is refused with `code`.
pub(super) async fn chat_run(
    database: &DatabaseConnection,
    id: &str,
    code: &'static str,
    terminal_message: &'static str,
) -> Result<agent_run::Model> {
    let run = agent_run::Entity::find_by_id(id)
        .one(database)
        .await
        .map_err(|_| typed("agent_run_read_failed", "The run could not be read."))?
        .ok_or_else(|| typed("agent_run_not_found", "This run does not exist."))?;
    if run.host != "t3_thread" {
        return Err(typed(code, terminal_message));
    }
    Ok(run)
}

fn invalid_input(message: &'static str) -> Error {
    typed("invalid_input", message)
}

pub(super) fn typed(code: &'static str, message: &'static str) -> Error {
    Error::new(message).extend_with(|_, extension| extension.set("code", code))
}
