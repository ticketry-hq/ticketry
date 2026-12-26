use std::sync::atomic::Ordering;
use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};

use super::link_fixture::{assert_ends, read_until, Link, SLOW_WRITES};

#[tokio::test]
async fn a_paired_phone_uses_the_installed_schema() {
    let link = Link::on().await;
    let phone = link.paired().await;
    assert_eq!(
        phone.graphql("{ ready }", json!({})).await,
        json!({ "data": { "ready": true } })
    );
    let failed = phone.graphql("{ missing }", json!({})).await;
    assert!(
        failed["errors"].is_array(),
        "GraphQL answers its own errors"
    );
}

#[tokio::test]
async fn a_write_still_finishes_when_the_phone_hangs_up() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let hung_up = link
        .call(Method::POST, "/graphql")
        .bearer_auth(&phone.token)
        .json(&json!({ "query": "mutation { slowWrite }" }))
        .timeout(Duration::from_millis(100))
        .send()
        .await;
    assert!(hung_up.is_err());
    assert_eq!(SLOW_WRITES.load(Ordering::SeqCst), 0);

    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(SLOW_WRITES.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_subscription_arrives_as_events_and_completes() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let mut stream = phone.subscribe("twice").await;
    assert_eq!(stream.status(), 200);
    assert_eq!(stream.headers()["content-type"], "text/event-stream");

    let events = read_until(&mut stream, "complete").await;
    let frames: Vec<Value> = events
        .split("\n\n")
        .filter(|event| !event.is_empty())
        .map(|event| serde_json::from_str(event.strip_prefix("data: ").unwrap()).unwrap())
        .collect();
    assert_eq!(
        frames,
        [
            json!({ "type": "next", "payload": { "data": { "twice": 1 } } }),
            json!({ "type": "next", "payload": { "data": { "twice": 2 } } }),
            json!({ "type": "complete" }),
        ]
    );
    assert_ends(&mut stream).await;
}

#[tokio::test]
async fn a_malformed_subscription_is_refused() {
    let link = Link::on().await;
    let phone = link.paired().await;
    for (body, code) in [
        (
            json!({ "subscriptionId": "sub 1", "request": "{}" }),
            "invalid_request",
        ),
        (json!({ "subscriptionId": "sub-1" }), "invalid_request"),
        (
            json!({ "subscriptionId": "sub-1", "request": "not json" }),
            "subscription_refused",
        ),
    ] {
        let (status, refused) = phone.post("/graphql/subscribe", body).await;
        assert_eq!((status, &refused["code"]), (422, &json!(code)), "{refused}");
    }
}
