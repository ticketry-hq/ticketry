//! Preflight proves the run-host columns of a Rust-owned installation agree:
//! a chat-host Agent Run names its environment and thread, and its launch
//! effect targets the same host as the run.

mod common;

use std::path::Path;

use common::installation_corpus as corpus;
use ticketry_installation::{Area, PreflightReport, Verdict};

async fn adopt_every_capability(data_directory: &Path) {
    ticketry_work_management::adopt(data_directory).await.unwrap();
    ticketry_runs::adopt(data_directory).await.unwrap();
    ticketry_agent_execution::adopt_execution(data_directory)
        .await
        .unwrap();
    ticketry_terminal::adopt_terminal_persistence(data_directory)
        .await
        .unwrap();
}

fn codes(report: &PreflightReport) -> Vec<&str> {
    report.defects.iter().map(|defect| defect.code.as_str()).collect()
}

#[tokio::test]
async fn an_adopted_installation_answers_the_run_host_rules() {
    let installation = corpus::install("current-representative");
    adopt_every_capability(installation.path()).await;
    let classified = ticketry_installation::classify(installation.path())
        .await
        .unwrap();

    let report = ticketry_installation::preflight(installation.path(), &classified)
        .await
        .unwrap();

    assert_eq!(report.verdict(), Verdict::Adoptable, "{:#?}", report.defects);
    for skipped in &report.skipped {
        assert!(
            !skipped.missing_requirement.ends_with(".host")
                && !skipped.missing_requirement.contains("t3_"),
            "the run-host rules must run after adoption: {skipped:?}"
        );
    }
}

#[tokio::test]
async fn a_chat_run_without_its_thread_behind_a_terminal_effect_is_refused() {
    let installation = corpus::install("current-representative");
    adopt_every_capability(installation.path()).await;
    let classified = ticketry_installation::classify(installation.path())
        .await
        .unwrap();
    corpus::execute_unconstrained(
        installation.path(),
        "UPDATE agent_runs SET host='t3_thread', t3_environment_id='env-1' WHERE id='run-893'",
    )
    .await;

    let report = ticketry_installation::preflight(installation.path(), &classified)
        .await
        .unwrap();

    assert_eq!(report.verdict(), Verdict::Refused);
    for code in ["chat-run-identity-incomplete", "launch-effect-host-mismatch"] {
        let defect = report
            .defects
            .iter()
            .find(|defect| defect.code == code)
            .unwrap_or_else(|| panic!("{code} not reported; found {:?}", codes(&report)));
        assert_eq!(defect.area, Area::EffectHistory);
        assert_eq!(defect.count, 1);
    }
}
