use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::extract::Query;
use axum::extract::ws::{Message as ServerMessage, WebSocketUpgrade};
use axum::response::Redirect;
use axum::routing::get;
use futures_util::StreamExt;
use tokio::net::TcpListener;

use super::*;

const RPC: &str = "payload.signature-_~";
const MEDIA: &str = "media+/";
/// Stands in for T3 Code's own ports, which tests never name (plan D19).
const T3_CODE_PORTS: RangeInclusive<u16> = 41_000..=41_010;

fn tickets(origin: String, rpc: &str) -> LinkedPeerTunnelTickets {
    LinkedPeerTunnelTickets::new(
        origin,
        "test-environment".into(),
        WsTicket::new(rpc.to_owned()),
        WsTicket::new(MEDIA.to_owned()),
        T3_CODE_PORTS,
    )
}

#[tokio::test]
async fn preview_dials_with_the_media_ticket_and_sends_one_binary_rpc_proof() {
    let router = Router::new().route(
        "/api/preview/tunnel",
        get(
            |Query(query): Query<HashMap<String, String>>, upgrade: WebSocketUpgrade| async move {
                assert_eq!(query.len(), 2);
                assert_eq!(query["port"], "42123");
                assert_eq!(query["wsTicket"], MEDIA);
                upgrade.on_upgrade(|mut socket| async move {
                    let first = socket.recv().await.unwrap().unwrap();
                    assert_eq!(
                        first,
                        ServerMessage::Binary(format!("{RPC}\n").into_bytes().into())
                    );
                    socket
                        .send(ServerMessage::Binary(vec![0, 255, 84, 51].into()))
                        .await
                        .unwrap();
                    let next = socket.recv().await.unwrap().unwrap();
                    assert_eq!(next, ServerMessage::Binary(vec![7, 0, 8].into()));
                    socket.send(next).await.unwrap();
                })
            },
        ),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut socket = tickets(origin, RPC).open(42_123).await.unwrap();
    let exchange = async {
        let greeting = socket.next().await.unwrap().unwrap();
        assert_eq!(greeting, Message::Binary(vec![0, 255, 84, 51].into()));
        let application = Message::Binary(vec![7, 0, 8].into());
        socket.send(application.clone()).await.unwrap();
        assert_eq!(socket.next().await.unwrap().unwrap(), application);
    };
    tokio::time::timeout(Duration::from_secs(2), exchange)
        .await
        .unwrap();
    server.abort();
}

#[tokio::test]
async fn preview_refuses_redirects_without_returning_the_media_ticket_in_the_error() {
    let received_redirect = Arc::new(AtomicBool::new(false));
    let observed = received_redirect.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route(
            "/api/preview/tunnel",
            get(|| async { Redirect::temporary("/different") }),
        )
        .route(
            "/different",
            get(move || async move {
                observed.store(true, Ordering::SeqCst);
            }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    assert_eq!(
        tickets(origin, RPC).open(42_123).await.unwrap_err(),
        LinkedPeerError::TunnelFailed
    );
    assert!(!received_redirect.load(Ordering::SeqCst));
    server.abort();
}

#[tokio::test]
async fn preview_refuses_reserved_ports_before_connecting() {
    for port in [0, 1023, 41_000, 41_005, 41_010] {
        assert_eq!(
            tickets("http://127.0.0.1:0".into(), RPC)
                .open(port)
                .await
                .unwrap_err(),
            LinkedPeerError::TunnelPortRefused
        );
    }
}

#[test]
fn preview_proof_uses_the_live_character_rules_and_single_delimiter() {
    for ticket in [
        "",
        "a\nb",
        "a\nb\n",
        "a\r",
        "a+/",
        "☃",
        &"a".repeat(PROOF_FRAME_LIMIT),
    ] {
        assert_eq!(proof_frame(ticket), Err(LinkedPeerError::TicketFailed));
    }
    assert_eq!(
        proof_frame(&"a".repeat(PROOF_FRAME_LIMIT - 1))
            .unwrap()
            .len(),
        PROOF_FRAME_LIMIT
    );
    assert_eq!(
        proof_frame(RPC).unwrap().into_data().as_ref(),
        format!("{RPC}\n").as_bytes()
    );
}

#[test]
fn preview_uses_tls_and_preserves_the_verified_authority() {
    assert_eq!(
        preview_url("https://example.invalid:8443", 42_123, MEDIA)
            .unwrap()
            .as_str(),
        "wss://example.invalid:8443/api/preview/tunnel?port=42123&wsTicket=media%2B%2F",
    );
    assert!(tls_config().is_ok());
}
