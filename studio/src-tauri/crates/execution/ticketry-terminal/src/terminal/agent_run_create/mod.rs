//! `agent_run_create`: the one restricted create for chat runs.
//!
//! A chat run lives in a T3 thread (host `t3_thread`). Terminal Conversations
//! keep `terminal_session_create`, so this operation has no host field and no
//! terminal branch. It returns the generated `AgentRuns` model. Why it is an
//! authored create rather than generated CRUD is recorded in
//! `create-audit.md`.
#![allow(non_snake_case)]

mod launch;

use sea_orm::DatabaseConnection;
use seaography::{
    async_graphql::{Context, Error, ErrorExtensions, Result},
    CustomFields, CustomInputType,
};
use ticketry_entities::agent_run;
use ticketry_launch::RunHosts;

use super::launch::TerminalLaunchService;

#[derive(CustomInputType)]
#[seaography(input_type_name = "AgentRunCreateInput")]
struct AgentRunCreateInput {
    clientRequestId: String,
    chatEnvironmentId: Option<String>,
    projectId: String,
    moduleId: Option<String>,
    provider: Option<String>,
    model: Option<String>,
    prompt: String,
}

struct AgentRunCreateMutations;

#[CustomFields]
impl AgentRunCreateMutations {
    async fn agent_run_create(
        ctx: &Context<'_>,
        input: AgentRunCreateInput,
    ) -> Result<agent_run::Model> {
        let hosts = ctx
            .data::<RunHosts>()
            .map_err(|_| typed("chat_host_unavailable", "Chat host is not running"))?;
        if hosts.chat.ready_for_environment(input.chatEnvironmentId.as_deref(), false).is_err() {
            return Err(typed("chat_host_unavailable", "Chat host is not running"));
        }
        let prompt = input.prompt.trim();
        if prompt.is_empty() {
            return Err(typed("invalid_input", "A chat needs a first message."));
        }
        let Some(module_id) = input.moduleId.filter(|value| !value.trim().is_empty()) else {
            return Err(typed("invalid_input", "A chat needs a module."));
        };
        let service = ctx.data::<TerminalLaunchService>().map_err(|_| {
            typed(
                "terminal_launch_unavailable",
                "Terminal launch is unavailable.",
            )
        })?;
        let database = ctx.data::<DatabaseConnection>()?;
        launch::launch_chat(
            service,
            database,
            &hosts.chat,
            launch::ChatLaunchInput {
                chat_environment_id: input.chatEnvironmentId,
                client_request_id: input.clientRequestId,
                project_id: input.projectId,
                module_id,
                provider: input.provider,
                model: input.model,
                prompt: prompt.to_owned(),
            },
        )
        .await
    }
}

pub(crate) fn register(mut builder: seaography::Builder) -> seaography::Builder {
    builder.register_custom_input::<AgentRunCreateInput>();
    builder.register_custom_mutation::<AgentRunCreateMutations>();
    builder
}

fn typed(code: &'static str, message: &str) -> Error {
    Error::new(message.to_owned())
        .extend_with(|_, extension| extension.set("code", code))
        .extend_with(|_, extension| extension.set("detail", message))
}
