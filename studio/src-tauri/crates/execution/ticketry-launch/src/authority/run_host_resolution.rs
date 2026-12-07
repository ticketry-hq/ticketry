//! Which host a launch runs in: the request's host, else a terminal.
//!
//! The frontend resolves the user's default host and chooses the mutation, so
//! no launch path reads a stored default here. A future Rust reader of the
//! stored default converts it with `RunHostKind`'s `FromStr`.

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
}
