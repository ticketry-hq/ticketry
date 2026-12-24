use std::time::Duration;

use ticketry_launch::ChatHostSlot;
use ticketry_phone_link::PhoneLinkService;

use super::link_fixture::{assert_ends, config, read_until, tiny_host, Link};

#[tokio::test]
async fn it_stays_off_until_turned_on_and_remembers() {
    let directory = tempfile::tempdir().unwrap();
    let host = tiny_host(ChatHostSlot::new()).await;
    let link = PhoneLinkService::start(config(directory.path(), 0), host.clone()).await;
    let status = link.status();
    assert!(!status.enabled && !status.listening, "{status:?}");
    assert_eq!(status.problem, None);
    assert!(
        link.create_code().is_err(),
        "no code for a link that is off"
    );
    assert!(
        !directory.path().join("phone-link.json").exists(),
        "an unused link leaves nothing behind"
    );

    assert!(link.set_enabled(true).await.unwrap().listening);
    link.shutdown().await;
    assert!(!link.status().listening);
    assert!(link.status().enabled, "quitting is not turning off");

    let link = PhoneLinkService::start(config(directory.path(), 0), host).await;
    assert!(link.status().listening, "on again at the next launch");
    link.shutdown().await;
}

#[tokio::test]
async fn a_busy_port_is_a_problem_to_show_and_can_be_tried_again() {
    let directory = tempfile::tempdir().unwrap();
    let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = occupied.local_addr().unwrap().port();
    let host = tiny_host(ChatHostSlot::new()).await;
    let link = PhoneLinkService::start(config(directory.path(), port), host).await;

    let status = link.set_enabled(true).await.unwrap();
    assert!(status.enabled && !status.listening);
    assert!(status.problem.unwrap().contains(&port.to_string()));

    drop(occupied);
    let status = link.set_enabled(true).await.unwrap();
    assert!(status.listening);
    assert_eq!(status.problem, None);
    assert_eq!(status.address, format!("http://127.0.0.1:{port}"));

    assert!(!link.set_enabled(false).await.unwrap().listening);
    let _free = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("turning off lets go of the port");
}

#[tokio::test]
async fn removing_a_phone_ends_its_open_streams_and_no_other() {
    let link = Link::on().await;
    let (phone, other) = (link.paired().await, link.paired().await);
    let mut stream = phone.subscribe("endless").await;
    let mut kept = other.subscribe("endless").await;
    read_until(&mut stream, "\"endless\":2").await;
    read_until(&mut kept, "\"endless\":2").await;

    link.service.remove_device(&phone.id).unwrap();

    assert_ends(&mut stream).await;
    let still_open = tokio::time::timeout(Duration::from_millis(200), kept.chunk()).await;
    assert!(still_open.is_err(), "the other phone keeps its stream");
}

#[tokio::test]
async fn turning_off_ends_open_streams_and_a_waiting_code() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let mut stream = phone.subscribe("endless").await;
    read_until(&mut stream, "\"endless\":2").await;
    let code = link.service.create_code().unwrap().code;

    let status = tokio::time::timeout(Duration::from_secs(2), link.service.set_enabled(false))
        .await
        .expect("an open stream must not hold the link")
        .unwrap();

    assert!(!status.enabled && !status.listening);
    assert_eq!(status.devices.len(), 1, "phones stay paired");
    assert_ends(&mut stream).await;

    link.service.set_enabled(true).await.unwrap();
    assert_eq!(link.try_code(&code).await.status(), 403);
    assert_eq!(
        phone.graphql("{ ready }", serde_json::json!({})).await["data"]["ready"],
        true
    );
}

#[tokio::test]
async fn shutdown_ends_open_streams_at_once() {
    let link = Link::on().await;
    let phone = link.paired().await;
    let mut stream = phone.subscribe("endless").await;
    read_until(&mut stream, "\"endless\":2").await;
    tokio::time::timeout(Duration::from_secs(2), link.service.shutdown())
        .await
        .expect("an open stream must not hold shutdown");
    assert_ends(&mut stream).await;
}
