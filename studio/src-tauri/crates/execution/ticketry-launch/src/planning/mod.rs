//! Approved provider launch planning.
//!
//! Durable launch material contains policy and identity facts only. Provider
//! executables, hook commands, MCP authorization, settings overlays, and
//! concrete workspace paths are resolved when an effect is executed.

mod error;
#[cfg(test)]
mod golden_tests;
mod instant_naming;
mod materialize;
#[cfg(test)]
mod mcp_golden_tests;
mod mcp_profile;
#[cfg(test)]
mod mcp_profile_golden_tests;
mod prompt;
mod provider;
mod types;

pub use instant_naming::instant_request;
pub(crate) use instant_naming::source_reference as instant_source_reference;

pub use error::{LaunchPlanningError, LaunchPlanningErrorCode};
pub use materialize::{materialize, mcp_server_spec, ExecutionAuthority, McpServerSpec};
pub use prompt::{
    build_document_chat_prompt, build_instant_prompt, build_planning_prompt, build_task_prompt,
    DocumentChatPrompt, InstantPrompt, ModulePromptFacts, PlanningPrompt, TaskPromptFacts,
    TaskPromptInput, TaskSummary,
};
pub use provider::{provider_contract, Provider, ProviderContract, StartupScreen, TimeoutUnit};
pub use types::{
    DurableLaunchMaterial, LaunchKind, MaterializedLaunch, ProviderOptions, RuntimeSettings,
    WorkspaceIdentity,
};
