//! Shared provider registration and the detached startup guard.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sea_orm::DatabaseConnection;
use tauri::Manager;
use ticketry_provider::{
    register_claude_global_mcp, register_codex_global_mcp, GlobalMcpRegistrationContext,
    GlobalMcpRegistrationOutcome,
};
use ticketry_settings::GlobalMcpSetupDecision;
use ticketry_tool_discovery::{discover_tool, SupportedTool};

#[path = "global_mcp_installation.rs"]
mod installation;
pub(crate) use installation::{install_desktop_global_mcp, GlobalMcpSetupResult};

#[path = "global_mcp_connections.rs"]
mod connections;
pub(crate) use connections::check_global_mcp_connections;

pub(crate) const DATA_DIRECTORY_OVERRIDES: [&str; 4] = [
    "TICKETRY_DATA_DIR",
    "TICKETRY_PRODUCT_DATA_DIR",
    "MUXED_DATA_DIR",
    "TICKETRY_DATA_DIR_NAME",
];

#[derive(Clone)]
pub(crate) struct GlobalMcpStartupContext {
    hook_runner: PathBuf,
    data_directory: PathBuf,
    claude_config_file: Option<PathBuf>,
    claude_executable: Option<PathBuf>,
    codex_config_file: Option<PathBuf>,
    codex_executable: Option<PathBuf>,
    packaged_app: bool,
    development_build: bool,
    data_directory_overrides: [bool; 4],
    setup_decision: Option<GlobalMcpSetupDecision>,
}

impl GlobalMcpStartupContext {
    pub(crate) fn for_desktop(
        hook_runner: PathBuf,
        data_directory: PathBuf,
        setup_decision: Option<GlobalMcpSetupDecision>,
    ) -> Self {
        Self {
            hook_runner,
            data_directory,
            claude_config_file: None,
            claude_executable: None,
            codex_config_file: None,
            codex_executable: None,
            packaged_app: installed_packaged_app(),
            development_build: cfg!(debug_assertions),
            data_directory_overrides: DATA_DIRECTORY_OVERRIDES
                .map(|name| std::env::var_os(name).is_some()),
            setup_decision,
        }
    }
}

/// Read the persisted setup decision; an unreadable row counts as undecided.
pub(crate) async fn persisted_setup_decision(
    database: &DatabaseConnection,
) -> Option<GlobalMcpSetupDecision> {
    ticketry_settings::load_global_mcp_setup(database)
        .await
        .unwrap_or(None)
}

/// Start registration from a decision read out of persisted settings. Startup
/// reads the same acceptance gate as explicit Settings installation; neither
/// trusts a caller's claim of acceptance.
pub(crate) fn start_global_mcp_registration(
    application: &tauri::AppHandle,
    setup_decision: Option<GlobalMcpSetupDecision>,
    hook_runner: &Path,
    data_directory: &Path,
) {
    let trace = application
        .state::<crate::desktop::startup_trace::DesktopStartupTrace>()
        .inner()
        .clone();
    let connection_trace = trace.clone();
    application
        .state::<GlobalMcpStartupRegistration>()
        .start_with_connection_report(
            GlobalMcpStartupContext::for_desktop(
                hook_runner.to_owned(),
                data_directory.to_owned(),
                setup_decision,
            ),
            move |event| trace.record_global_mcp_registration(event),
            move |event| connection_trace.record_global_mcp_registration(event),
        );
}

pub(crate) fn installed_packaged_app() -> bool {
    #[cfg(target_os = "macos")]
    {
        let Ok(executable) = std::env::current_exe() else {
            return false;
        };
        let Some(macos) = executable.parent() else {
            return false;
        };
        let Some(contents) = macos.parent() else {
            return false;
        };
        let Some(bundle) = contents.parent() else {
            return false;
        };
        macos.file_name().is_some_and(|name| name == "MacOS")
            && contents.file_name().is_some_and(|name| name == "Contents")
            && bundle
                .extension()
                .is_some_and(|extension| extension == "app")
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Tauri patches this metadata while bundling; raw Cargo release builds
        // have no bundle type and must not edit the user's provider state.
        tauri::utils::platform::bundle_type().is_some()
    }
}

/// Finite trace fields: arbitrary provider diagnostics and config values cannot leak.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize)]
pub(crate) struct GlobalMcpStartupEvent {
    pub(crate) provider: &'static str,
    pub(crate) outcome: &'static str,
    pub(crate) reason: Option<&'static str>,
}

/// Retained as Tauri state so service retries cannot repeat provider registration.
/// Only an accepted setup consumes the once-per-process start, so accepting
/// after a skipped startup still registers without a restart.
#[derive(Default)]
pub(crate) struct GlobalMcpStartupRegistration {
    started: AtomicBool,
}

impl GlobalMcpStartupRegistration {
    #[cfg(test)]
    pub(crate) fn start(
        &self,
        context: GlobalMcpStartupContext,
        report: impl Fn(GlobalMcpStartupEvent) + Send + Sync + 'static,
    ) {
        self.start_with_connection_report(context, report, |_| {});
    }

    fn start_with_connection_report(
        &self,
        context: GlobalMcpStartupContext,
        report: impl Fn(GlobalMcpStartupEvent) + Send + Sync + 'static,
        connection_report: impl Fn(GlobalMcpStartupEvent) + Send + Sync + 'static,
    ) {
        if let Some(reason) = excluded(&context) {
            for provider in ["claude", "codex"] {
                report(GlobalMcpStartupEvent {
                    provider,
                    outcome: "skipped",
                    reason: Some(reason),
                });
            }
            return;
        }
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        let report = Arc::new(report);
        let worker_report = Arc::clone(&report);
        // No join handle is retained: config locks, filesystem IO and executable
        // discovery never gate readiness, listener startup or provider launches.
        if std::thread::Builder::new()
            .name("ticketry-global-mcp".into())
            .spawn(move || {
                let providers = std::cell::RefCell::new(Vec::with_capacity(2));
                register_providers(context.clone(), &|event| {
                    worker_report(event);
                    providers.borrow_mut().push(event);
                });
                for event in providers
                    .borrow()
                    .iter()
                    .filter(|event| matches!(event.outcome, "registered" | "updated" | "unchanged"))
                {
                    connection_report(GlobalMcpStartupEvent {
                        provider: event.provider,
                        outcome: "connection_checking",
                        reason: None,
                    });
                }
                let result = tauri::async_runtime::block_on(
                    connections::validate_registered_connections(context, providers.into_inner()),
                );
                for provider in result.providers {
                    if let Some(connection) = provider.connection {
                        connection_report(GlobalMcpStartupEvent {
                            provider: provider.registration.provider,
                            outcome: match connection.outcome {
                                "connected" => "connection_connected",
                                "failed" => "connection_failed",
                                _ => "connection_skipped",
                            },
                            reason: connection.reason,
                        });
                    }
                }
            })
            .is_err()
        {
            for provider in ["claude", "codex"] {
                report(GlobalMcpStartupEvent {
                    provider,
                    outcome: "failed",
                    reason: Some("worker_unavailable"),
                });
            }
        }
    }
}

/// Development exclusions win over a persisted acceptance; neither touches
/// provider files, so both are decided before the worker starts.
fn excluded(context: &GlobalMcpStartupContext) -> Option<&'static str> {
    if !context.packaged_app
        || context.development_build
        || context.data_directory_overrides.into_iter().any(|set| set)
    {
        return Some("development_instance");
    }
    (context.setup_decision != Some(GlobalMcpSetupDecision::Accepted))
        .then_some("setup_not_accepted")
}

fn register_providers(context: GlobalMcpStartupContext, report: &impl Fn(GlobalMcpStartupEvent)) {
    // Startup and explicit installation share these writers. Discovery must
    // stay on their worker because even a bounded version probe can take seconds.
    let executable = context.claude_executable.or_else(|| {
        let discovered = discover_tool(SupportedTool::Claude);
        discovered
            .executable
            .then_some(discovered.path)
            .flatten()
            .map(PathBuf::from)
    });
    let outcome = register_claude_global_mcp(GlobalMcpRegistrationContext {
        hook_runner: &context.hook_runner,
        data_directory: &context.data_directory,
        config_file: context.claude_config_file.as_deref(),
        executable: executable.as_deref(),
    });
    report(provider_event("claude", outcome));
    let executable = context.codex_executable.or_else(|| {
        let discovered = discover_tool(SupportedTool::Codex);
        discovered
            .executable
            .then_some(discovered.path)
            .flatten()
            .map(PathBuf::from)
    });
    let outcome = register_codex_global_mcp(GlobalMcpRegistrationContext {
        hook_runner: &context.hook_runner,
        data_directory: &context.data_directory,
        config_file: context.codex_config_file.as_deref(),
        executable: executable.as_deref(),
    });
    report(provider_event("codex", outcome));
}

fn provider_event(
    provider: &'static str,
    outcome: GlobalMcpRegistrationOutcome,
) -> GlobalMcpStartupEvent {
    let (outcome, reason) = match outcome {
        GlobalMcpRegistrationOutcome::Registered => ("registered", None),
        GlobalMcpRegistrationOutcome::Updated => ("updated", None),
        GlobalMcpRegistrationOutcome::Unchanged => ("unchanged", None),
        GlobalMcpRegistrationOutcome::Skipped { reason } => (
            "skipped",
            Some(match reason.as_str() {
                "foreign_entry" => "foreign_entry",
                "provider_not_installed" => "provider_not_installed",
                _ => "provider_skipped",
            }),
        ),
        GlobalMcpRegistrationOutcome::Failed { diagnostic } => (
            "failed",
            Some(match diagnostic.as_str() {
                "locked" => "locked",
                "invalid_state" => "invalid_state",
                "state_changed" => "state_changed",
                "write_failed" => "write_failed",
                "invalid_paths" => "invalid_paths",
                "configuration_path_unavailable" => "configuration_path_unavailable",
                "state_read_failed" => "state_read_failed",
                _ => "registration_failed",
            }),
        ),
    };
    GlobalMcpStartupEvent {
        provider,
        outcome,
        reason,
    }
}

#[cfg(test)]
#[path = "global_mcp_registration_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "global_mcp_installation_tests.rs"]
mod installation_tests;

#[cfg(test)]
#[path = "global_mcp_connection_tests.rs"]
mod connection_tests;
