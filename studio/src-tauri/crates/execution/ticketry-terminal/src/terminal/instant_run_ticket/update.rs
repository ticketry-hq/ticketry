#![allow(non_snake_case)]

use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, IntoActiveModel, QueryFilter,
    Set, TransactionTrait,
};
use seaography::{
    async_graphql::{
        dynamic::{TypeRef, ValueAccessor},
        Context, Error, ErrorExtensions, Result,
    },
    BuilderContext, CustomFields, CustomInputType, SeaResult,
};
use ticketry_entities::{agent_run, launch_material};

use super::close::close_chat_run;
use super::end::end_chat_run;
use super::outside_activity::acknowledge_outside_activity;
use super::reopen::reopen_chat_run;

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
    reopen: SentBool,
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
            input.reopen.0.sent(),
        ];
        if sent.iter().filter(|sent| **sent).count() != 1 {
            return Err(invalid_input(
                "Send exactly one of conversationTitle, end, acknowledgeOutsideActivity, close or reopen.",
            ));
        }
        match (
            input.conversationTitle.0,
            input.end.0,
            input.acknowledgeOutsideActivity.0,
            input.close.0,
            input.reopen.0,
        ) {
            (Sent::Value(title), _, _, _, _) => update(database, &id, &title).await,
            (Sent::Null, _, _, _, _) => Err(invalid_input("conversationTitle cannot be null.")),
            (_, Sent::Value(true), _, _, _) => end_chat_run(database, &id).await,
            (_, Sent::Null | Sent::Value(false), _, _, _) => {
                Err(invalid_input("end accepts only true."))
            }
            (_, _, Sent::Value(true), _, _) => acknowledge_outside_activity(database, &id).await,
            (_, _, Sent::Null | Sent::Value(false), _, _) => Err(invalid_input(
                "acknowledgeOutsideActivity accepts only true.",
            )),
            (_, _, _, Sent::Value(true), _) => close_chat_run(database, &id).await,
            (_, _, _, Sent::Null | Sent::Value(false), _) => {
                Err(invalid_input("close accepts only true."))
            }
            (_, _, _, _, Sent::Value(true)) => reopen_chat_run(ctx, database, &id).await,
            _ => Err(invalid_input("reopen accepts only true.")),
        }
    }
}

pub(crate) fn register(mut builder: seaography::Builder) -> seaography::Builder {
    builder.register_custom_input::<AgentRunUpdateInput>();
    builder.register_custom_mutation::<AgentRunMutations>();
    builder
}

async fn update(database: &DatabaseConnection, id: &str, title: &str) -> Result<agent_run::Model> {
    let title = title.trim();
    if title.is_empty() {
        return Err(typed(
            "conversation_title_invalid",
            "Enter a conversation name.",
        ));
    }
    let transaction = database.begin().await.map_err(storage)?;
    let Some((material, Some(run))) = launch_material::Entity::find()
        .find_also_related(agent_run::Entity)
        .filter(launch_material::Column::AgentRunId.eq(id))
        .filter(launch_material::Column::Scope.eq("instant"))
        .filter(launch_material::Column::DocRelPath.is_null())
        .filter(agent_run::Column::Scope.eq("instant"))
        .filter(agent_run::Column::EndedAt.is_null())
        .one(&transaction)
        .await
        .map_err(storage)?
    else {
        return Err(ineligible());
    };
    if material.issue_id != run.issue_id
        || material.project_id.trim().is_empty()
        || material.module_id.trim().is_empty()
    {
        return Err(ineligible());
    }
    // IntoActiveModel leaves existing columns Unchanged: the title is the only
    // Set field. Provider, lifecycle and durable terminal identities stay owned
    // by their existing writers.
    let mut patch = run.into_active_model();
    patch.conversation_title = Set(Some(title.to_owned()));
    let run = patch.update(&transaction).await.map_err(storage)?;
    transaction.commit().await.map_err(storage)?;
    Ok(run)
}

fn ineligible() -> Error {
    typed(
        "conversation_title_ineligible",
        "This Instant conversation cannot be renamed.",
    )
}

fn storage(_: sea_orm::DbErr) -> Error {
    typed(
        "conversation_title_write_failed",
        "The conversation name could not be saved.",
    )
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

pub(super) fn typed(code: &'static str, message: &str) -> Error {
    Error::new(message).extend_with(|_, extension| extension.set("code", code))
}
