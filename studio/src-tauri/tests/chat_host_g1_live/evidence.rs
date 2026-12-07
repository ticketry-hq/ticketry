//! G1 outcomes: one redacted NDJSON line per check, appended to the file
//! `TICKETRY_G1_EVIDENCE` names (stderr when unset), and a verdict table.

use std::io::Write;

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    /// The harness could not decide (F7 without its token): not a D-1 outcome.
    Blocked,
    /// Recorded only; never blocks G1.
    Recorded,
}

#[derive(Debug, Default)]
pub struct Evidence {
    pub provider: String,
    rows: Vec<(String, Verdict, Value)>,
}

impl Evidence {
    pub fn new(provider: &str) -> Self {
        Self {
            provider: provider.to_owned(),
            rows: Vec::new(),
        }
    }

    /// Records one check. `detail` must already be redacted.
    pub fn record(&mut self, check: &str, verdict: Verdict, detail: Value) {
        let line = json!({
            "at": chrono::Utc::now().to_rfc3339(),
            "provider": self.provider,
            "check": check,
            "verdict": format!("{verdict:?}"),
            "detail": detail,
        });
        match std::env::var_os("TICKETRY_G1_EVIDENCE") {
            Some(path) => {
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .expect("open the G1 evidence file");
                writeln!(file, "{line}").unwrap();
            }
            None => eprintln!("{line}"),
        }
        self.rows.push((check.to_owned(), verdict, detail));
    }

    pub fn check(&mut self, check: &str, passed: bool, detail: Value) {
        let verdict = if passed { Verdict::Pass } else { Verdict::Fail };
        self.record(check, verdict, detail);
    }

    /// The checks that did not pass and block G1 for this provider.
    pub fn blocking_failures(&self, blocking: &[&str]) -> Vec<String> {
        blocking
            .iter()
            .filter(|check| {
                let verdicts = self
                    .rows
                    .iter()
                    .filter(|(name, _, _)| name == *check)
                    .map(|(_, verdict, _)| *verdict)
                    .collect::<Vec<_>>();
                // A check never recorded was skipped, and a skip is a failure.
                verdicts.is_empty() || verdicts.iter().any(|verdict| *verdict != Verdict::Pass)
            })
            .map(|check| (*check).to_owned())
            .collect()
    }

    pub fn summary(&self) -> String {
        self.rows
            .iter()
            .map(|(check, verdict, _)| format!("{} {check}: {verdict:?}", self.provider))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
