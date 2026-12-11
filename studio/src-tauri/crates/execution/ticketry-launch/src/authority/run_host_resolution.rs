//! Which host a launch runs in.
//!
//! A Conversation's host comes from its request: the frontend resolves the
//! user's default for the composer (`resolve_run_host`). A ticket run's host
//! is resolved here in Rust (`resolve_ticket_host`, D-9): a person's per-run
//! choice wins; otherwise the stored default applies only when a chat host is
//! installed, so a build with the chat gate closed ignores a stored
//! `t3_thread` and runs in a terminal. There is no silent fallback from an
//! installed host that cannot take a ticket now (D-10). The stored default's
//! allowlist lives in config-tier ticketry-settings, which cannot name
//! `RunHostKind`; the tier test below keeps the two equal.

use ticketry_runs::RunHostKind;
use ticketry_settings::InstantLaunchSettings;

use crate::run_host::{ChatHostSlot, RunHostError};
use crate::terminal_session::TerminalLaunchError;

/// An explicit host wins; a request that did not ask runs in a terminal.
pub(crate) fn resolve_run_host(request: Option<RunHostKind>) -> RunHostKind {
    request.unwrap_or(RunHostKind::Terminal)
}

/// The host a ticket stage run uses: `choice` (a person's per-run pick)
/// first, then `setting`'s default when `slot` has a host installed or
/// expected (an installed release still being checked), else a terminal. Chat that the installed host cannot take now (not Ready, names
/// not reconciled, no ticket authority) is refused `chat_host_unavailable`.
pub fn resolve_ticket_host(
    choice: Option<RunHostKind>,
    setting: &InstantLaunchSettings,
    slot: &ChatHostSlot,
    environment: Option<&str>,
) -> Result<RunHostKind, TerminalLaunchError> {
    if environment.is_some() && choice == Some(RunHostKind::Terminal) {
        return Err(RunHostError::Unsupported.into());
    }
    let choice = environment.map(|_| RunHostKind::T3Thread).or(choice);
    let host = match choice {
        Some(host) => host,
        None if slot.host().is_none() && !slot.host_expected() => return Ok(RunHostKind::Terminal),
        None => setting
            .default_host
            .parse::<RunHostKind>()
            .unwrap_or(RunHostKind::Terminal),
    };
    if host == RunHostKind::T3Thread && slot.ready_for_environment(environment, true).is_err() {
        return Err(RunHostError::Unavailable.into());
    }
    Ok(host)
}

#[cfg(test)]
#[path = "run_host_resolution_tests.rs"]
mod ticket_host_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_host_wins_and_none_is_a_terminal() {
        assert_eq!(resolve_run_host(None), RunHostKind::Terminal);
        assert_eq!(
            resolve_run_host(Some(RunHostKind::T3Thread)),
            RunHostKind::T3Thread
        );
        assert_eq!(
            resolve_run_host(Some(RunHostKind::Terminal)),
            RunHostKind::Terminal
        );
    }

    #[test]
    fn every_host_round_trips_through_its_stored_name() {
        for kind in [RunHostKind::Terminal, RunHostKind::T3Thread] {
            assert_eq!(kind.as_str().parse::<RunHostKind>(), Ok(kind));
        }
        assert!("chat".parse::<RunHostKind>().is_err());
    }

    /// Every host, named through an exhaustive match so a new variant fails
    /// to compile here until the settings allowlist is checked against it.
    fn every_host() -> [RunHostKind; 2] {
        let hosts = [RunHostKind::Terminal, RunHostKind::T3Thread];
        for host in hosts {
            match host {
                RunHostKind::Terminal | RunHostKind::T3Thread => {}
            }
        }
        hosts
    }

    #[test]
    fn the_default_host_setting_allows_exactly_the_run_hosts() {
        let setting = |host: &str| {
            ticketry_settings::InstantLaunchSettings::new(String::new(), false, host.to_owned())
        };
        for kind in every_host() {
            let saved = setting(kind.as_str()).expect("every run host is a valid default");
            assert_eq!(saved.default_host.parse::<RunHostKind>(), Ok(kind));
        }
        assert!(setting("chat").is_none());
        assert_eq!(
            ticketry_settings::InstantLaunchSettings::default()
                .default_host
                .parse::<RunHostKind>(),
            Ok(resolve_run_host(None))
        );
    }
}
