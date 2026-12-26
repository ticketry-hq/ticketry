//! The environment-variable contract for the desktop process. Every variable
//! the desktop reads is named here so the launch surface stays enumerable.

use std::env;

pub const SMOKE_EXIT_AFTER_STARTUP: &str = "MUXED_DESKTOP_SMOKE_EXIT_AFTER_STARTUP";
pub const ACCEPTANCE_EXIT_AFTER_STARTUP: &str = "MUXED_DESKTOP_ACCEPTANCE_EXIT_AFTER_STARTUP";
pub const DEVELOPMENT_LOG_PATH_ENV: &str = "MUXED_DEVELOPMENT_LOG_PATH";
pub const DESKTOP_ORIGIN_ENV: &str = "MUXED_DESKTOP_ORIGIN";
pub const PLANNER_PORT_ENV: &str = "TICKETRY_PLANNER_PORT";
pub const PHONE_LINK_PORT_ENV: &str = "TICKETRY_PHONE_LINK_PORT";
pub const STARTUP_TRACE_ID_ENV: &str = "MUXED_STARTUP_TRACE_ID";
#[cfg(debug_assertions)]
pub const DEVELOPMENT_FORCE_PANIC_ABORT_ENV: &str = "MUXED_DEVELOPMENT_FORCE_PANIC_ABORT";
/// Agent-chat builds only: the supervised T3 chat host's executable override
/// (absolute path; unset means the installed release) and its port (default
/// 47830). The chat-host crate reads them itself; the test pins the names.
#[cfg(all(test, target_os = "macos", feature = "agent-chat"))]
pub use ticketry_chat_host::T3_EXECUTABLE_VARIABLE as CHAT_HOST_EXECUTABLE_ENV;

pub fn development_log_path() -> Option<std::path::PathBuf> {
    env::var_os(DEVELOPMENT_LOG_PATH_ENV).map(Into::into)
}

pub fn startup_trace_id() -> Option<String> {
    env::var(STARTUP_TRACE_ID_ENV)
        .ok()
        .filter(|value| !value.is_empty())
}

#[cfg(debug_assertions)]
pub fn development_panic_abort_requested() -> bool {
    env::var(DEVELOPMENT_FORCE_PANIC_ABORT_ENV).as_deref() == Ok("1")
}

pub fn smoke_startup_exit_requested() -> bool {
    env::var(SMOKE_EXIT_AFTER_STARTUP).as_deref() == Ok("1")
}

pub fn automated_startup_exit_requested() -> bool {
    smoke_startup_exit_requested() || env::var(ACCEPTANCE_EXIT_AFTER_STARTUP).as_deref() == Ok("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automated_exit_includes_smoke_mode() {
        assert!(
            !automated_startup_exit_requested()
                || smoke_startup_exit_requested()
                || env::var(ACCEPTANCE_EXIT_AFTER_STARTUP).as_deref() == Ok("1")
        );
    }

    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    #[test]
    fn the_chat_host_variables_are_named() {
        assert_eq!(CHAT_HOST_EXECUTABLE_ENV, "TICKETRY_T3_EXECUTABLE");
        assert_eq!(ticketry_chat_host::T3_PORT_VARIABLE, "TICKETRY_T3_PORT");
    }
}

pub(crate) fn planner_port() -> Result<u16, String> {
    match env::var(PLANNER_PORT_ENV) {
        Ok(port) => port
            .parse::<u16>()
            .map_err(|_| "TICKETRY_PLANNER_PORT must be a port between 0 and 65535".to_owned()),
        Err(env::VarError::NotPresent) => Ok(0),
        Err(_) => Err("TICKETRY_PLANNER_PORT must contain a valid port".to_owned()),
    }
}

/// The phone link's port: fixed, because a phone keeps the address it paired
/// with. A value that is no port is ignored rather than stopping startup.
pub(crate) fn phone_link_port() -> u16 {
    let Ok(chosen) = env::var(PHONE_LINK_PORT_ENV) else {
        return ticketry_phone_link::PHONE_LINK_PORT;
    };
    chosen.parse().unwrap_or_else(|_| {
        eprintln!("{PHONE_LINK_PORT_ENV} must be a port between 0 and 65535; using the default");
        ticketry_phone_link::PHONE_LINK_PORT
    })
}

/// Resolve the launcher's selected origin, falling back to Tauri's dev URL.
pub(crate) fn planner_frontend_origin(
    config: &tauri::Config,
) -> Result<Option<ticketry_planner::PlannerFrontendOrigin>, String> {
    let origin = match env::var(DESKTOP_ORIGIN_ENV) {
        Ok(origin) => Some(origin),
        Err(env::VarError::NotPresent) => config
            .build
            .dev_url
            .as_ref()
            .map(|url| url.origin().ascii_serialization()),
        Err(_) => {
            return Err("MUXED_DESKTOP_ORIGIN must contain a valid frontend origin".to_owned())
        }
    };
    origin
        .as_deref()
        .map(ticketry_planner::PlannerFrontendOrigin::parse)
        .transpose()
}
