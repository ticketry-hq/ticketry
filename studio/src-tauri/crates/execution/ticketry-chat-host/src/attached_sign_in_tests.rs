use std::sync::{Arc, Mutex};

use super::*;
use crate::attached_auth_http::{SessionRead, mint_pairing_token, read_session};
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_support::FakeServer;

const CODE: &str = "AB23CD45EF67";

fn link(server: &FakeServer) -> String {
    format!("http://127.0.0.1:{}/pair#token={CODE}", server.port())
}

async fn allow(_environment: String) -> Result<(), String> {
    Ok(())
}

/// A port on 127.0.0.1 with no listener.
async fn dead_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

/// A local server that answers 404 everywhere: not T3.
async fn not_t3() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, axum::Router::new()).await.unwrap();
    });
    port
}

#[tokio::test]
async fn sign_in_connects_and_returns_the_record_to_save() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    server.state.auth.set_environment_id("env-user");
    let seen = Arc::new(Mutex::new(None));
    let seen_by_guard = seen.clone();
    let signed_in = connect(&link(&server), move |environment| async move {
        *seen_by_guard.lock().unwrap() = Some(environment);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(seen.lock().unwrap().as_deref(), Some("env-user"));
    let connection = signed_in.connection();
    assert_eq!(connection.origin, server.origin());
    assert_eq!(connection.environment_id, "env-user");
    assert_eq!(connection.server_version, "0.1.14");
    assert_eq!(connection.protocol, T3_PIN.protocol);
    assert!(
        REQUIRED_SCOPES
            .iter()
            .all(|scope| connection.scopes.iter().any(|held| held == scope))
    );
    let lifetime = connection.expires_at - connection.connected_at;
    assert_eq!(lifetime.num_days(), 30);
    assert_eq!(signed_in.record.bearer.expose_for_header(), ROOT_BEARER);
    assert_eq!(server.state.auth.paths(), vec!["/oauth/token"]);
}

/// overhaul-945, Rust half: another protocol refuses before the code is
/// spent; another server version connects.
#[tokio::test]
async fn overhaul_945_sign_in_another_protocol_refuses_and_another_version_connects() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    server.state.auth.set_protocol(T3_PIN.protocol + 1);
    assert_eq!(
        connect(&link(&server), allow).await.unwrap_err(),
        ConnectRefusal::ProtocolDiffers {
            found: T3_PIN.protocol + 1,
            needs: T3_PIN.protocol
        }
    );
    assert!(server.state.auth.paths().is_empty());

    server.state.auth.set_protocol(T3_PIN.protocol);
    server.set_version("0.2.7");
    let signed_in = connect(&link(&server), allow).await.unwrap();
    assert_eq!(signed_in.connection().server_version, "0.2.7");
}

/// Plan D17/D20: a guard that refuses leaves the code unspent.
#[tokio::test]
async fn sign_in_a_refusing_guard_leaves_the_code_unspent() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    let refusal = connect(&link(&server), |_| async {
        Err("End your 2 live chats first.".to_owned())
    })
    .await
    .unwrap_err();
    assert_eq!(
        refusal,
        ConnectRefusal::Blocked("End your 2 live chats first.".to_owned())
    );
    assert!(server.state.auth.paths().is_empty());
    connect(&link(&server), allow).await.unwrap();
}

#[tokio::test]
async fn sign_in_a_used_code_is_expired_or_used() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    connect(&link(&server), allow).await.unwrap();
    assert_eq!(
        connect(&link(&server), allow).await.unwrap_err(),
        ConnectRefusal::LinkExpiredOrUsed
    );
}

#[tokio::test]
async fn sign_in_names_the_missing_scopes() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    server
        .state
        .auth
        .set_scope("orchestration:read orchestration:operate settings:write");
    assert_eq!(
        connect(&link(&server), allow).await.unwrap_err(),
        ConnectRefusal::MissingScopes(vec![
            "providers:manage".to_owned(),
            "access:write".to_owned()
        ])
    );
}

#[tokio::test]
async fn sign_in_nothing_answering_and_not_t3_are_told_apart() {
    let port = dead_port().await;
    let text = format!("http://127.0.0.1:{port}/pair#token={CODE}");
    assert_eq!(
        connect(&text, allow).await.unwrap_err(),
        ConnectRefusal::NotAnswering
    );
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    server
        .state
        .unhealthy
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        connect(&link(&server), allow).await.unwrap_err(),
        ConnectRefusal::NotAnswering,
        "a T3 still starting (503) is not answering yet"
    );
    let other = not_t3().await;
    let text = format!("http://127.0.0.1:{other}/pair#token={CODE}");
    assert_eq!(
        connect(&text, allow).await.unwrap_err(),
        ConnectRefusal::NotT3
    );
    assert_eq!(
        connect("http://127.0.0.1/pair", allow).await.unwrap_err(),
        ConnectRefusal::NotAPairingLink
    );
}

#[tokio::test]
async fn sign_in_never_shows_the_code_or_the_bearer() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    let signed_in = connect(&link(&server), allow).await.unwrap();
    assert_eq!(signed_in.record.bearer.expose_for_header(), ROOT_BEARER);
    let shown = format!("{signed_in:?} {:?}", signed_in.connection());
    assert!(
        !shown.contains(ROOT_BEARER) && !shown.contains(CODE),
        "{shown}"
    );
    let refusals = [
        ConnectRefusal::NotAPairingLink,
        ConnectRefusal::NoPort,
        ConnectRefusal::NotAnswering,
        ConnectRefusal::NotT3,
        ConnectRefusal::ExchangeFailed,
        ConnectRefusal::LinkExpiredOrUsed,
        ConnectRefusal::ProtocolDiffers { found: 3, needs: 2 },
        ConnectRefusal::MissingScopes(vec!["access:write".to_owned()]),
    ];
    for refusal in refusals {
        let shown = format!("{refusal:?} {refusal}");
        assert!(!shown.contains(ROOT_BEARER) && !shown.contains(CODE));
    }
}

#[tokio::test]
async fn auth_http_mints_a_chat_view_token_and_reads_the_session() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    let signed_in = connect(&link(&server), allow).await.unwrap();
    let bearer = &signed_in.record.bearer;
    let token = mint_pairing_token(
        &server.origin(),
        bearer,
        "ticketry-chat-3fa2",
        &["orchestration:read", "orchestration:operate"],
    )
    .await
    .unwrap();
    assert!(!format!("{token:?}").contains("view-sentinel"));
    assert_eq!(token.expose_for_url_fragment(), "view-sentinel-1");
    assert_eq!(
        server.state.auth.pairing_requests(),
        vec![serde_json::json!({"label": "ticketry-chat-3fa2",
            "scopes": ["orchestration:read", "orchestration:operate"]})]
    );
    assert_eq!(
        read_session(&server.origin(), bearer).await,
        SessionRead::Authenticated
    );
    server.state.auth.revoke();
    assert_eq!(
        read_session(&server.origin(), bearer).await,
        SessionRead::NotAuthenticated
    );
    let dead = format!("http://127.0.0.1:{}", dead_port().await);
    assert_eq!(read_session(&dead, bearer).await, SessionRead::Unreachable);
}

#[tokio::test]
async fn sign_in_does_not_send_the_code_if_the_origin_changes_after_the_guard() {
    let server = FakeServer::start().await;
    server.state.auth.add_code(CODE);
    server.state.auth.set_environment_id("env-original");
    let replacement = server.state.clone();
    let refusal = connect(&link(&server), move |environment| async move {
        assert_eq!(environment, "env-original");
        replacement.auth.set_environment_id("env-replacement");
        Ok(())
    })
    .await
    .unwrap_err();
    assert_eq!(refusal, ConnectRefusal::NotT3);
    assert!(server.state.auth.paths().is_empty());
    assert_ne!(
        connect(&link(&server), allow)
            .await
            .unwrap()
            .connection()
            .environment_id,
        "env-original"
    );
}
