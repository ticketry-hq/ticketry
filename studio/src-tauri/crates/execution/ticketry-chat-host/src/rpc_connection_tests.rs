use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::test_support::{eventually, FakeServer};

fn bearer() -> BearerToken {
    BearerToken::new("tok-1".into())
}

#[tokio::test]
async fn a_request_gets_its_exit_value() {
    let server = FakeServer::start().await;
    let connection = RpcConnection::open(&server.origin(), &bearer())
        .await
        .unwrap();
    let value = connection.call("test.echo", json!({"a": 1})).await.unwrap();
    assert_eq!(value, json!({"echo": {"a": 1}}));
    let frame = &server.client_frames()[0];
    assert_eq!(frame["_tag"], "Request");
    assert_eq!(frame["id"], "1");
    assert_eq!(frame["headers"], json!([]));
}

#[tokio::test]
async fn die_and_fail_map_to_distinct_errors() {
    let server = FakeServer::start().await;
    let connection = RpcConnection::open(&server.origin(), &bearer())
        .await
        .unwrap();
    assert_eq!(
        connection.call("test.fail", json!({})).await,
        Err(RpcError::Rejected {
            tag: "OrchestrationV2DispatchCommandError".into(),
            message: "Thread exists.".into()
        })
    );
    assert_eq!(
        connection.call("test.die", json!({})).await,
        Err(RpcError::Defect)
    );
}

#[tokio::test]
async fn every_chunk_is_acknowledged_and_a_ping_is_answered() {
    let server = FakeServer::start().await;
    let connection = RpcConnection::open(&server.origin(), &bearer())
        .await
        .unwrap();
    assert_eq!(
        connection.call("test.chunks", json!({})).await.unwrap(),
        json!("chunked")
    );
    assert_eq!(
        connection.call("test.ping", json!({})).await.unwrap(),
        json!("pinged")
    );
    let acked = eventually(Duration::from_secs(2), || {
        let frames = server.client_frames();
        frames
            .iter()
            .filter(|f| f["_tag"] == "Ack" && f["requestId"] == "1")
            .count()
            == 2
            && frames.iter().any(|f| f["_tag"] == "Pong")
    })
    .await;
    assert!(acked, "{:?}", server.client_frames());
}

#[tokio::test]
async fn a_silent_server_times_out_and_the_request_is_interrupted() {
    let server = FakeServer::start().await;
    let timing = RpcTiming {
        call_timeout: Duration::from_millis(200),
        ..RpcTiming::default()
    };
    let connection = RpcConnection::open_with(&server.origin(), &bearer(), timing)
        .await
        .unwrap();
    assert_eq!(
        connection.call("test.silent", json!({})).await,
        Err(RpcError::Timeout)
    );
    assert!(
        eventually(Duration::from_secs(2), || server
            .client_frames()
            .iter()
            .any(|f| f["_tag"] == "Interrupt" && f["requestId"] == "1"))
        .await
    );
}

#[tokio::test]
async fn read_silence_ends_the_connection() {
    let server = FakeServer::start().await;
    let timing = RpcTiming {
        read_timeout: Duration::from_millis(150),
        ..RpcTiming::default()
    };
    let connection = RpcConnection::open_with(&server.origin(), &bearer(), timing)
        .await
        .unwrap();
    assert_eq!(
        connection.call("test.silent", json!({})).await,
        Err(RpcError::Timeout)
    );
}

#[tokio::test]
async fn an_expired_bearer_is_auth_expired() {
    let server = FakeServer::start().await;
    let error = RpcConnection::open(&server.origin(), &BearerToken::new("tok-expired".into()))
        .await
        .unwrap_err();
    assert_eq!(error, RpcError::AuthExpired);
}

#[tokio::test]
async fn a_refused_connect_never_formats_the_ticket() {
    let server = FakeServer::start().await;
    server.state.refuse_ws.store(true, Ordering::SeqCst);
    let error = RpcConnection::open(&server.origin(), &bearer())
        .await
        .unwrap_err();
    let shown = format!("{error} {error:?}");
    assert!(
        !shown.contains("tk-") && !shown.contains("wsTicket"),
        "{shown}"
    );
    assert_eq!(error, RpcError::AuthExpired);
}

#[tokio::test]
async fn after_the_reader_ends_calls_fail_fast_with_transport() {
    let server = FakeServer::start().await;
    let connection = RpcConnection::open(&server.origin(), &bearer())
        .await
        .unwrap();
    let fast = Duration::from_secs(2);
    let waiting = tokio::time::timeout(fast, connection.call("test.close", json!({})))
        .await
        .expect("the waiting call is failed when the server closes");
    assert_eq!(waiting, Err(RpcError::Transport));
    let later = tokio::time::timeout(fast, connection.call("test.echo", json!({})))
        .await
        .expect("a call on an ended connection does not wait its 30 s timeout");
    assert_eq!(later, Err(RpcError::Transport));
}

#[tokio::test]
async fn after_read_silence_a_new_call_fails_fast() {
    let server = FakeServer::start().await;
    let timing = RpcTiming {
        read_timeout: Duration::from_millis(100),
        ..RpcTiming::default()
    };
    let connection = RpcConnection::open_with(&server.origin(), &bearer(), timing)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    let later = tokio::time::timeout(
        Duration::from_secs(2),
        connection.call("test.echo", json!({})),
    )
    .await
    .expect("no 30 s wait");
    assert_eq!(later, Err(RpcError::Transport));
}
