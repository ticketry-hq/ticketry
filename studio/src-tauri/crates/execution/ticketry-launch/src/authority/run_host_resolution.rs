//! Which host a launch runs in: the request's host, else a terminal.
//!
//! The frontend resolves the user's default host and chooses the mutation, so
//! no launch path reads a stored default here. A future Rust reader of the
//! stored default converts it with `RunHostKind`'s `FromStr`. The stored
//! default's allowlist lives in config-tier ticketry-settings, which cannot
//! name `RunHostKind`; the tier test below keeps the two equal.

use ticketry_runs::RunHostKind;

/// An explicit host wins; a request that did not ask runs in a terminal.
pub(crate) fn resolve_run_host(request: Option<RunHostKind>) -> RunHostKind {
    request.unwrap_or(RunHostKind::Terminal)
}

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
