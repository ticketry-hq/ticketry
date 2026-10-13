//! Live, read-only checks of each provider's configured connection.

use super::installation::{
    GlobalMcpConnectionResult, GlobalMcpProviderResult, GlobalMcpSetupResult,
};
use super::{excluded, GlobalMcpStartupContext, GlobalMcpStartupEvent};
use ticketry_provider::{
    validate_claude_global_mcp, validate_codex_global_mcp, GlobalMcpRegistrationContext,
    GlobalMcpValidationOutcome,
};

pub(crate) async fn check_global_mcp_connections(
    context: GlobalMcpStartupContext,
) -> GlobalMcpSetupResult {
    if let Some(reason) = excluded(&context) {
        return GlobalMcpSetupResult::uniform("skipped", reason);
    }
    let providers = ["claude", "codex"]
        .map(|provider| GlobalMcpStartupEvent {
            provider,
            outcome: "unchanged",
            reason: None,
        })
        .into();
    validate_registered_connections(context, providers).await
}

pub(super) async fn validate_registered_connections(
    context: GlobalMcpStartupContext,
    providers: Vec<GlobalMcpStartupEvent>,
) -> GlobalMcpSetupResult {
    let (claude, codex) = futures_util::future::join(
        validate_provider(
            &context,
            "claude",
            providers.iter().find(|event| event.provider == "claude"),
        ),
        validate_provider(
            &context,
            "codex",
            providers.iter().find(|event| event.provider == "codex"),
        ),
    )
    .await;
    GlobalMcpSetupResult {
        providers: providers
            .into_iter()
            .map(|registration| GlobalMcpProviderResult {
                connection: Some(if registration.provider == "claude" {
                    claude
                } else {
                    codex
                }),
                registration,
            })
            .collect(),
    }
}

async fn validate_provider(
    context: &GlobalMcpStartupContext,
    provider: &str,
    registration: Option<&GlobalMcpStartupEvent>,
) -> GlobalMcpConnectionResult {
    let Some(registration) = registration else {
        return GlobalMcpConnectionResult {
            outcome: "failed",
            reason: Some("worker_unavailable"),
        };
    };
    if !matches!(registration.outcome, "registered" | "updated" | "unchanged") {
        return GlobalMcpConnectionResult {
            outcome: "skipped",
            reason: Some("registration_refused"),
        };
    }
    let claude = provider == "claude";
    let connection = GlobalMcpRegistrationContext {
        hook_runner: &context.hook_runner,
        data_directory: &context.data_directory,
        config_file: if claude {
            context.claude_config_file.as_deref()
        } else {
            context.codex_config_file.as_deref()
        },
        executable: if claude {
            context.claude_executable.as_deref()
        } else {
            context.codex_executable.as_deref()
        },
    };
    match if claude {
        validate_claude_global_mcp(connection).await
    } else {
        validate_codex_global_mcp(connection).await
    } {
        GlobalMcpValidationOutcome::Connected => GlobalMcpConnectionResult {
            outcome: "connected",
            reason: None,
        },
        GlobalMcpValidationOutcome::Failed { reason } => GlobalMcpConnectionResult {
            outcome: "failed",
            reason: Some(reason),
        },
        GlobalMcpValidationOutcome::Skipped { reason } => GlobalMcpConnectionResult {
            outcome: "skipped",
            reason: Some(reason),
        },
    }
}
