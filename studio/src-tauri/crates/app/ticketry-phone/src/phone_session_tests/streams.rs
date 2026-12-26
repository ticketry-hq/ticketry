use std::time::Duration;

use axum::body::Bytes;
use serde_json::json;
use tokio::sync::mpsc;

use super::fake_mac::FakeMac;
use super::{code_and_reason, Phone, TEST_LIMITS};
use crate::link_failure::LinkFailureCode::{NeedsUpdate, Refused, Removed, Unreachable};

const COMPLETE: &str = r#"{"type":"complete"}"#;

/// What the page hears on one subscription.
struct Page(mpsc::UnboundedReceiver<String>);

impl Page {
    async fn subscribe(phone: &Phone, id: &str) -> Self {
        let (page, sink) = Self::channel();
        let accepted = phone.session.subscribe(id, r#"{"query":"q"}"#, sink).await;
        assert_eq!(accepted.unwrap(), r#"{"type":"accepted"}"#);
        page
    }

    fn channel() -> (Self, crate::graphql_stream::FrameSink) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (
            Self(receiver),
            Box::new(move |frame| drop(sender.send(frame))),
        )
    }

    async fn next(&mut self) -> String {
        tokio::time::timeout(Duration::from_secs(5), self.0.recv())
            .await
            .expect("a frame in time")
            .expect("a frame before the stream closed")
    }

    /// The end is announced once and nothing follows it.
    async fn hears_the_end(mut self) {
        assert_eq!(self.next().await, COMPLETE);
        let after = tokio::time::timeout(Duration::from_secs(5), self.0.recv()).await;
        assert_eq!(after.expect("the stream to close"), None);
    }
}

fn send(stream: &mpsc::UnboundedSender<Bytes>, text: &'static str) {
    stream.send(Bytes::from_static(text.as_bytes())).unwrap();
}

#[tokio::test]
async fn frames_arrive_whole_and_in_order_until_the_mac_closes_the_stream() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let stream = mac.stream();
    let mut page = Page::subscribe(&phone, "runs-1").await;
    let heard = mac.heard().pop().unwrap();
    assert_eq!(heard.call, "POST /phone-link/graphql/subscribe");
    assert_eq!(
        heard.body,
        json!({ "subscriptionId": "runs-1", "request": r#"{"query":"q"}"# })
    );

    send(&stream, ": keep-alive\n\nda");
    send(&stream, "ta: {\"n\":1}\n");
    send(&stream, "\ndata: {\"n\":2}\n\n: keep-al");
    send(&stream, "ive\n\n");
    assert_eq!(page.next().await, r#"{"n":1}"#);
    assert_eq!(page.next().await, r#"{"n":2}"#);
    drop(stream);
    page.hears_the_end().await;
    assert!(!phone.session.unsubscribe("runs-1"));
}

#[tokio::test]
async fn the_macs_own_complete_is_not_repeated() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let stream = mac.stream();
    let page = Page::subscribe(&phone, "runs-1").await;
    send(
        &stream,
        "data: {\"type\":\"complete\"}\n\ndata: {\"n\":9}\n\n",
    );
    page.hears_the_end().await;
}

#[tokio::test]
async fn keep_alives_hold_a_stream_open_and_silence_ends_it() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let stream = mac.stream();
    let mut page = Page::subscribe(&phone, "runs-1").await;
    for _ in 0..5 {
        tokio::time::sleep(TEST_LIMITS.silence / 3).await;
        send(&stream, ": keep-alive\n\n");
    }
    send(&stream, "data: {\"n\":1}\n\n");
    assert_eq!(page.next().await, r#"{"n":1}"#);
    // The sender stays open: only the silence can end this.
    page.hears_the_end().await;
    drop(stream);
}

#[tokio::test]
async fn unsubscribing_ends_one_stream_and_frees_its_name() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let first = mac.stream();
    let page = Page::subscribe(&phone, "runs-1").await;
    let (_, sink) = Page::channel();
    let twice = phone
        .session
        .subscribe("runs-1", "{}", sink)
        .await
        .unwrap_err();
    assert_eq!(
        code_and_reason(twice),
        (Refused, Some("subscription_active".into()))
    );

    assert!(phone.session.unsubscribe("runs-1"));
    assert!(!phone.session.unsubscribe("runs-1"));
    let second = mac.stream();
    let mut reopened = Page::subscribe(&phone, "runs-1").await;
    page.hears_the_end().await;
    // The first stream's end must not have taken the second one with it.
    send(&second, "data: {\"n\":2}\n\n");
    assert_eq!(reopened.next().await, r#"{"n":2}"#);
    assert!(phone.session.unsubscribe("runs-1"));
    reopened.hears_the_end().await;
    // The Mac sees the first connection close.
    tokio::time::timeout(Duration::from_secs(5), first.closed())
        .await
        .unwrap();
}

#[tokio::test]
async fn forgetting_the_mac_ends_every_stream() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let _first = mac.stream();
    let runs = Page::subscribe(&phone, "runs-1").await;
    let _second = mac.stream();
    let tickets = Page::subscribe(&phone, "tickets-1").await;
    phone.session.forget().unwrap();
    runs.hears_the_end().await;
    tickets.hears_the_end().await;
}

#[tokio::test]
async fn a_refused_subscription_fails_instead_of_completing() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    for (status, expected) in [(401, Removed), (426, NeedsUpdate), (502, Unreachable)] {
        mac.answers(status, "");
        let (mut page, sink) = Page::channel();
        let failure = phone
            .session
            .subscribe("runs-1", "{}", sink)
            .await
            .unwrap_err();
        assert_eq!(code_and_reason(failure), (expected, None), "{status}");
        assert_eq!(page.0.recv().await, None);
    }
}

#[tokio::test]
async fn unsubscribing_while_the_mac_is_still_answering_ends_the_wait() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    mac.never_answers();
    let (page, sink) = Page::channel();
    let opening = phone.session.subscribe("runs-1", "{}", sink);
    let stopping = async {
        while mac.calls().last().map(String::as_str) != Some("POST /phone-link/graphql/subscribe") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(phone.session.unsubscribe("runs-1"));
    };
    let (accepted, ()) = futures_util::future::join(opening, stopping).await;
    accepted.unwrap();
    page.hears_the_end().await;
}
