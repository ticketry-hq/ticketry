//! The chat host's standing and live runs: what the claim and replacement
//! paths ask before they let a next agent start.

use ticketry_launch::{RunHost, RunHostError, RunStanding};

use crate::command_journal::CommandJournal;
use crate::test_chat_fake::ChatFixture;
use crate::test_store::MODULE;

async fn launched(fixture: &ChatFixture, request: &str) -> String {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    prepared.effect.agent_run_id.clone()
}

#[tokio::test]
async fn standing_is_live_then_ending_until_the_cleanup_is_confirmed() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched(&fixture, "req-standing").await;
    assert_eq!(fixture.host.standing(&run).await, Ok(RunStanding::Live));

    fixture.end(&run).await;
    assert_eq!(fixture.host.standing(&run).await, Ok(RunStanding::Ending));

    CommandJournal::mark_cleanup_done(&fixture.database, &run)
        .await
        .unwrap();
    assert_eq!(fixture.host.standing(&run).await, Ok(RunStanding::Ended));
    assert_eq!(
        fixture.host.standing("not-a-chat-run").await,
        Err(RunHostError::Unsupported)
    );
}

#[tokio::test]
async fn a_live_run_on_a_host_that_is_not_ready_is_unknown() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched(&fixture, "req-down").await;
    fixture.host_went_down();
    assert_eq!(fixture.host.standing(&run).await, Ok(RunStanding::Unknown));
}

#[tokio::test]
async fn live_runs_match_both_spellings_of_the_work_item_id() {
    let fixture = ChatFixture::start_ticketed().await;
    let run = launched(&fixture, "req-forms").await;
    let hyphenated = uuid::Uuid::parse_str(MODULE)
        .unwrap()
        .hyphenated()
        .to_string();
    for id in [MODULE.to_owned(), hyphenated] {
        assert_eq!(
            fixture.host.live_runs(&id).await.unwrap(),
            [run.clone()],
            "{id}"
        );
    }
}
