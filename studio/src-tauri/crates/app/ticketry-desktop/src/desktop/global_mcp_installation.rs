//! Awaited, retryable installation for the Settings and onboarding commands.

use super::{excluded, register_providers, GlobalMcpStartupContext, GlobalMcpStartupEvent};

#[derive(Debug, serde::Serialize)]
pub(crate) struct GlobalMcpSetupResult {
    pub(crate) providers: Vec<GlobalMcpProviderResult>,
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct GlobalMcpProviderResult {
    #[serde(flatten)]
    pub(crate) registration: GlobalMcpStartupEvent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) connection: Option<GlobalMcpConnectionResult>,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub(crate) struct GlobalMcpConnectionResult {
    pub(crate) outcome: &'static str,
    pub(crate) reason: Option<&'static str>,
}

impl GlobalMcpSetupResult {
    pub(super) fn uniform(outcome: &'static str, reason: &'static str) -> Self {
        Self {
            providers: ["claude", "codex"]
                .map(|provider| GlobalMcpProviderResult {
                    registration: GlobalMcpStartupEvent {
                        provider,
                        outcome,
                        reason: Some(reason),
                    },
                    connection: Some(GlobalMcpConnectionResult {
                        outcome: if outcome == "failed" {
                            "failed"
                        } else {
                            "skipped"
                        },
                        reason: Some(reason),
                    }),
                })
                .into(),
        }
    }
}

/// Exclusions are evaluated before locating packaged helpers, including in
/// development builds that have no packaged hook runner.
pub(crate) async fn install_desktop_global_mcp(
    application: tauri::AppHandle,
    data_directory: std::path::PathBuf,
    decision: Option<ticketry_settings::GlobalMcpSetupDecision>,
) -> Result<GlobalMcpSetupResult, String> {
    let context = tokio::task::spawn_blocking(move || {
        let mut context = GlobalMcpStartupContext::for_desktop(
            std::path::PathBuf::new(),
            data_directory,
            decision,
        );
        if excluded(&context).is_none() {
            context.hook_runner =
                crate::desktop::packaged_binaries::hook_runner_binary(&application)?;
        }
        Ok::<_, String>(context)
    })
    .await;
    match context {
        Ok(Ok(context)) => Ok(install_global_mcp_registration(context).await),
        Ok(Err(_)) => Ok(GlobalMcpSetupResult::uniform("failed", "invalid_paths")),
        Err(_) => Ok(GlobalMcpSetupResult::uniform(
            "failed",
            "worker_unavailable",
        )),
    }
}

/// Each explicit attempt awaits both provider outcomes and bypasses the startup
/// once guard. Discovery, locks and config IO stay off the async executor.
pub(crate) async fn install_global_mcp_registration(
    context: GlobalMcpStartupContext,
) -> GlobalMcpSetupResult {
    if let Some(reason) = excluded(&context) {
        return GlobalMcpSetupResult::uniform("skipped", reason);
    }
    let registration_context = context.clone();
    match tokio::task::spawn_blocking(move || register(registration_context)).await {
        Ok(providers) => {
            super::connections::validate_registered_connections(context, providers).await
        }
        Err(_) => GlobalMcpSetupResult::uniform("failed", "worker_unavailable"),
    }
}

fn register(context: GlobalMcpStartupContext) -> Vec<GlobalMcpStartupEvent> {
    let providers = std::cell::RefCell::new(Vec::with_capacity(2));
    register_providers(context, &|event| providers.borrow_mut().push(event));
    providers.into_inner()
}
