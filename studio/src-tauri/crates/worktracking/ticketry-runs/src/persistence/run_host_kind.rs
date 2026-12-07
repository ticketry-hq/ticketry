//! Where a run lives: a tmux terminal or a T3 Code thread.
//!
//! The value is stored as plain text on `agent_runs.host`,
//! `runs_launch_effects.host` and `terminal_launch_material.host`. Every row
//! written before the chat host existed reads as `terminal`. Unknown text is
//! an error, never a silent terminal.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The two places a run can live.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum RunHostKind {
    #[default]
    #[serde(rename = "terminal")]
    Terminal,
    #[serde(rename = "t3_thread")]
    T3Thread,
}

impl RunHostKind {
    pub const TERMINAL: &'static str = "terminal";
    pub const T3_THREAD: &'static str = "t3_thread";

    /// The stored text for this host.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => Self::TERMINAL,
            Self::T3Thread => Self::T3_THREAD,
        }
    }

    /// Parse the stored text; anything else is refused.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            Self::TERMINAL => Some(Self::Terminal),
            Self::T3_THREAD => Some(Self::T3Thread),
            _ => None,
        }
    }
}

impl fmt::Display for RunHostKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for RunHostKind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or_else(|| format!("unknown run host {value:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::RunHostKind;

    #[test]
    fn run_host_kind_round_trips_its_stored_text() {
        for host in [RunHostKind::Terminal, RunHostKind::T3Thread] {
            assert_eq!(host.as_str().parse::<RunHostKind>(), Ok(host));
            assert_eq!(
                serde_json::to_value(host).unwrap(),
                serde_json::json!(host.as_str())
            );
        }
        assert_eq!(RunHostKind::default(), RunHostKind::Terminal);
    }

    #[test]
    fn run_host_kind_refuses_unknown_text() {
        assert!("".parse::<RunHostKind>().is_err());
        assert!("Terminal".parse::<RunHostKind>().is_err());
        assert!(serde_json::from_str::<RunHostKind>("\"tmux\"").is_err());
    }
}
