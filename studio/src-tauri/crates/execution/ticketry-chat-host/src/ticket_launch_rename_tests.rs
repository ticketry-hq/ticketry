//! A Work Item renamed between a ticket launch's first payload save and a
//! resend never refuses the launch: the resend sends what was journalled.

use std::sync::atomic::Ordering;

use ticketry_launch::{RunHost, RunHostError};

use crate::test_chat_fake::ChatFixture;

const JOURNALLED_TITLE: &str = "CODING-7 · Title the thread · In Progress";

#[tokio::test]
async fn a_rename_between_the_first_save_and_a_resend_does_not_refuse_the_launch() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-renamed").await.unwrap();
    // The first send saves both payloads, then loses the registration reply.
    let ticket = &fixture.chat.ticket;
    ticket.drop_register_reply.store(true, Ordering::SeqCst);
    let pending = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(
        matches!(pending, RunHostError::Pending { .. }),
        "{pending:?}"
    );
    ticket.drop_register_reply.store(false, Ordering::SeqCst);
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 0);

    // A resend under the same lease whose ticket material carries a new name.
    let mut start = fixture.ticket_start(&prepared);
    start.ticket.as_mut().unwrap().name = "Renamed mid-launch".into();
    fixture.host.start(start).await.unwrap();

    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    let titles: Vec<_> = fixture
        .server
        .requests()
        .iter()
        .filter(|(_, payload)| payload["type"] == "thread.create")
        .map(|(_, payload)| payload["title"].clone())
        .collect();
    assert_eq!(titles, [JOURNALLED_TITLE]);
}
