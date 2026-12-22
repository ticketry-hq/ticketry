//! Reading a provider's model list from its installed command-line tool.
//!
//! Settings decides which providers can be asked and what the answer changes;
//! discovery decides which executable may run. This joins the two.

use std::sync::Arc;

use ticketry_provider::{CatalogCommand, Provider};
use ticketry_settings::ProviderModelSource;
use ticketry_tool_discovery::{read_tool_output, SupportedTool, ToolOutputError};

struct InstalledProviderCommands;

pub(crate) fn installed_provider_commands() -> Arc<dyn ProviderModelSource> {
    Arc::new(InstalledProviderCommands)
}

#[async_trait::async_trait]
impl ProviderModelSource for InstalledProviderCommands {
    async fn read(&self, provider: Provider, command: CatalogCommand) -> Result<Vec<u8>, String> {
        let tool = match provider {
            Provider::Claude => SupportedTool::Claude,
            Provider::Codex => SupportedTool::Codex,
            Provider::Gemini => SupportedTool::Gemini,
            Provider::Agy => SupportedTool::Agy,
        };
        tokio::task::spawn_blocking(move || read_tool_output(tool, command.args))
            .await
            .unwrap_or(Err(ToolOutputError::Failed))
            .map_err(|error| reason(tool.executable_name(), error))
    }
}

fn reason(tool: &str, error: ToolOutputError) -> String {
    match error {
        ToolOutputError::Unavailable => {
            format!("The {tool} command is not installed or cannot run.")
        }
        ToolOutputError::Failed => {
            format!("The {tool} command could not list its models. Check that it is signed in.")
        }
        ToolOutputError::TimedOut => format!("The {tool} command took too long to answer."),
    }
}
