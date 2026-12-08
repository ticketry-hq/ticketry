use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use serde_json::json;

use super::*;
use crate::test_phone_fake::PhoneFake;

/// An HTTP fixture answering the descriptor path with one canned reply and
/// counting what it was asked.
struct Fixture {
    port: u16,
    hits: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn fixture(status: u16, body: String, location: Option<String>) -> Fixture {
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = hits.clone();
    let router = Router::new().route(
        DESCRIPTOR_PATH,
        get(move || {
            let body = body.clone();
            let location = location.clone();
            counted.fetch_add(1, Ordering::SeqCst);
            async move {
                let status = StatusCode::from_u16(status).unwrap();
                match location {
                    Some(to) => (status, [(header::LOCATION, to)], body).into_response(),
                    None => (status, body).into_response(),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Fixture { port, hits, task }
}

fn descriptor(environment_id: &str, protocol: u32) -> String {
    json!({
        "environmentId": environment_id,
        "serverVersion": "0.1.14",
        "orchestrationProtocolVersion": protocol,
        "databaseMigration": 130,
    })
    .to_string()
}

/// Checks the address fixture against a sidecar fixture with id `env`.
async fn check(address: &Fixture, sidecar: &Fixture, fake: &PhoneFake) -> PhoneAddressCheck {
    check_phone_address(
        &fake.config_on(sidecar.port),
        &format!("http://127.0.0.1:{}", address.port),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn phone_address_check_reads_each_verdict() {
    let fake = PhoneFake::new();
    let sidecar = fixture(200, descriptor("env", 2), None).await;
    let cases = [
        (200, descriptor("env", 2), PhoneAddressCheck::Reaches),
        (200, descriptor("other", 2), PhoneAddressCheck::OtherServer),
        (
            200,
            descriptor("env", 3),
            PhoneAddressCheck::ProtocolDiffers { found: 3 },
        ),
        (200, "<html></html>".to_owned(), PhoneAddressCheck::NotT3),
        (200, "hello".to_owned(), PhoneAddressCheck::NotT3),
        (404, String::new(), PhoneAddressCheck::NotT3),
        (502, String::new(), PhoneAddressCheck::Unreachable),
        (503, String::new(), PhoneAddressCheck::Unreachable),
        (504, String::new(), PhoneAddressCheck::Unreachable),
    ];
    for (status, body, expected) in cases {
        let address = fixture(status, body.clone(), None).await;
        assert_eq!(
            check(&address, &sidecar, &fake).await,
            expected,
            "{status} {body}"
        );
        assert_eq!(address.hits.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn phone_address_check_follows_no_redirect() {
    let fake = PhoneFake::new();
    let sidecar = fixture(200, descriptor("env", 2), None).await;
    let target = fixture(200, descriptor("env", 2), None).await;
    let location = format!("http://127.0.0.1:{}{DESCRIPTOR_PATH}", target.port);
    let address = fixture(302, String::new(), Some(location)).await;
    assert_eq!(
        check(&address, &sidecar, &fake).await,
        PhoneAddressCheck::NotT3
    );
    assert_eq!(target.hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn phone_address_check_a_closed_port_is_unreachable_within_five_seconds() {
    let fake = PhoneFake::new();
    let sidecar = fixture(200, descriptor("env", 2), None).await;
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let started = Instant::now();
    let found = check_phone_address(
        &fake.config_on(sidecar.port),
        &format!("http://127.0.0.1:{closed}"),
    )
    .await
    .unwrap();
    assert_eq!(found, PhoneAddressCheck::Unreachable);
    assert!(started.elapsed() <= ADDRESS_CHECK_TIMEOUT + std::time::Duration::from_secs(1));
}

#[tokio::test]
async fn phone_address_check_an_unserving_host_probes_nothing() {
    let fake = PhoneFake::new();
    let sidecar = fixture(503, String::new(), None).await;
    let address = fixture(200, descriptor("env", 2), None).await;
    let found = check_phone_address(
        &fake.config_on(sidecar.port),
        &format!("http://127.0.0.1:{}", address.port),
    )
    .await;
    assert_eq!(found, Err(PhoneAccessError::HostNotServing));
    assert_eq!(found.unwrap_err().code(), "hostNotReady");
    assert_eq!(address.hits.load(Ordering::SeqCst), 0);
}

#[test]
fn phone_address_check_serializes_with_a_verdict_tag() {
    assert_eq!(
        serde_json::to_value(PhoneAddressCheck::ProtocolDiffers { found: 3 }).unwrap(),
        json!({"verdict": "protocolDiffers", "found": 3})
    );
    assert_eq!(
        serde_json::to_value(PhoneAddressCheck::NotT3).unwrap(),
        json!({"verdict": "notT3"})
    );
}
