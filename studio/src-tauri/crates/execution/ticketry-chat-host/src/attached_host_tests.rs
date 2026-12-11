use std::sync::atomic::Ordering;

use chrono::Utc;

use super::*;
use crate::attached_server_record::write_record;
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_support::FakeServer;

const WAIT: Duration = Duration::from_secs(5);

fn quick(data_dir: &std::path::Path) -> AttachedHostConfig {
    let mut config = AttachedHostConfig::new(data_dir.to_path_buf(), None, 1..=0);
    config.timing = AttachedTiming {
        poll_interval: Duration::from_millis(20),
        auth_interval: Duration::from_secs(60),
    };
    config
}

fn save(data_dir: &std::path::Path, origin: &str, environment: &str, bearer: &str) {
    let now = Utc::now();
    write_record(
        data_dir,
        &AttachedServerRecord {
            connection: AttachedConnection {
                origin: origin.to_owned(),
                environment_id: environment.to_owned(),
                server_version: "0.1.14".to_owned(),
                protocol: T3_PIN.protocol,
                scopes: Vec::new(),
                expires_at: now + chrono::Duration::days(30),
                connected_at: now,
            },
            bearer: BearerToken::new(bearer.to_owned()),
        },
    )
    .unwrap();
}

async fn settles_on(host: &AttachedHost, wanted: ChatHostStatus) {
    let mut status = host.subscribe_status();
    tokio::time::timeout(WAIT, status.wait_for(|status| *status == wanted))
        .await
        .unwrap_or_else(|_| panic!("never {wanted:?}; last {:?}", host.status()))
        .unwrap();
}

#[tokio::test]
async fn attached_host_with_no_record_is_off_and_publishes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Off).await;
    assert!(host.endpoint().is_none());
    assert!(host.connection().is_none());
    host.shutdown().await;
}

#[tokio::test]
async fn attached_host_is_ready_on_the_saved_server_with_its_own_names() {
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    server.state.auth.set_environment_id("env-user");
    save(data.path(), &server.origin(), "env-user", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Ready).await;
    let endpoint = host.endpoint().expect("an endpoint while Ready");
    assert_eq!(endpoint.origin(), server.origin());
    assert_eq!(endpoint.environment_id(), "env-user");
    assert_eq!(
        endpoint.session_id(),
        None,
        "the root session is never revoked"
    );
    assert_eq!(host.ready_epoch(), 1);
    assert_eq!(
        host.run_server_names(),
        RunServerNames::attached_for(data.path())
    );
    assert_eq!(host.connection().unwrap().environment_id, "env-user");
    host.shutdown().await;
}

/// overhaul-939 / plan D20: another environment on the saved port gets no
/// credential: no Authorization header, no exchange, no websocket ticket.
#[tokio::test]
async fn attached_host_sends_no_credential_to_another_environment() {
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    server.state.auth.set_environment_id("env-someone-else");
    save(data.path(), &server.origin(), "env-user", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(
        &host,
        ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged),
    )
    .await;
    host.check_now();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(host.endpoint().is_none());
    let seen = server.seen();
    assert!(!seen.is_empty(), "the descriptor was read");
    for (path, authorized) in &seen {
        assert!(!authorized, "{path} carried a credential");
        assert!(
            ![
                "/oauth/token",
                "/api/auth/websocket-ticket",
                "/api/auth/session",
                "/ws"
            ]
            .contains(&path.as_str()),
            "{path} was asked for"
        );
    }
    host.shutdown().await;
}

#[tokio::test]
async fn attached_host_reports_protocol_unreachable_and_expired_sign_in() {
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    save(data.path(), &server.origin(), "env-fake", ROOT_BEARER);
    server.state.auth.set_protocol(T3_PIN.protocol + 1);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(
        &host,
        ChatHostStatus::VersionMismatch {
            found: (T3_PIN.protocol + 1).to_string(),
            expected: T3_PIN.protocol.to_string(),
        },
    )
    .await;
    server.state.auth.set_protocol(T3_PIN.protocol);
    settles_on(&host, ChatHostStatus::Ready).await;

    // A restarting server answers 503: unreachable, not another server.
    server.state.unhealthy.store(true, Ordering::SeqCst);
    settles_on(&host, ChatHostStatus::Unreachable).await;
    assert!(host.endpoint().is_none());
    server.state.unhealthy.store(false, Ordering::SeqCst);
    settles_on(&host, ChatHostStatus::Ready).await;

    // Revoked on the server: found on Check again, not before a minute.
    server.state.auth.revoke();
    host.check_now();
    settles_on(
        &host,
        ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired),
    )
    .await;
    host.shutdown().await;
}

#[tokio::test]
async fn attached_host_holds_a_reported_expiry_until_a_new_sign_in() {
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    save(data.path(), &server.origin(), "env-fake", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Ready).await;
    host.report_auth_expired(&BearerToken::new(ROOT_BEARER.to_owned()));
    settles_on(
        &host,
        ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired),
    )
    .await;
    // The server still accepts the bearer, but the reported expiry holds
    // for that bearer through later polls and Check again.
    host.check_now();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        host.status(),
        ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired)
    );
    assert!(host.endpoint().is_none());
    host.shutdown().await;
}

/// Review finding: a connection opened with an earlier sign-in and refused
/// after a new link replaced it marks only that earlier sign-in, never the
/// current one.
#[tokio::test]
async fn a_refusal_of_an_earlier_sign_in_leaves_the_current_one_ready() {
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    save(data.path(), &server.origin(), "env-fake", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Ready).await;
    host.report_auth_expired(&BearerToken::new("tok-earlier-sign-in".to_owned()));
    host.check_now();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(host.status(), ChatHostStatus::Ready);
    assert!(host.endpoint().is_some());
    host.shutdown().await;
}

#[tokio::test]
async fn attached_host_follows_a_new_link_to_another_port() {
    let data = tempfile::tempdir().unwrap();
    let first = FakeServer::start().await;
    save(data.path(), &first.origin(), "env-fake", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Ready).await;
    let before = host.endpoint().unwrap();
    let epoch = host.ready_epoch();
    let mut status = host.subscribe_status();
    status.borrow_and_update();
    let second = FakeServer::start().await;
    save(data.path(), &second.origin(), "env-fake", ROOT_BEARER);
    // The host leaves Ready first, so chat views are rebuilt, not navigated.
    tokio::time::timeout(
        WAIT,
        status.wait_for(|status| *status == ChatHostStatus::Starting),
    )
    .await
    .expect("Starting between the two origins")
    .unwrap();
    tokio::time::timeout(WAIT, async {
        while host
            .endpoint()
            .is_none_or(|now| now.origin() == before.origin())
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the endpoint moves to the new origin");
    assert_eq!(host.endpoint().unwrap().origin(), second.origin());
    assert_eq!(
        host.ready_epoch(),
        epoch + 1,
        "a new Ready, so recovery runs"
    );
    host.shutdown().await;
}

/// overhaul-941 (Rust): a launch, watch, cleanup or settings connection that
/// the server refuses reports the expiry through `HostAccess`.
#[tokio::test]
async fn overhaul_941_a_refused_connection_reports_the_expired_sign_in() {
    use crate::host_access::HostAccess;
    use crate::rpc_connection::RpcError;
    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    save(data.path(), &server.origin(), "env-fake", ROOT_BEARER);
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Ready).await;
    let access = HostAccess::Attached(host.clone());
    let endpoint = access.endpoint().unwrap();
    assert!(access.open_connection(&endpoint).await.is_ok());
    server.state.refuse_ws.store(true, Ordering::SeqCst);
    assert_eq!(
        access.open_connection(&endpoint).await.err(),
        Some(RpcError::AuthExpired)
    );
    settles_on(
        &host,
        ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired),
    )
    .await;
    assert!(!access.is_ready());
    host.shutdown().await;
}

/// Plan S5: an automated launch while the user's server is Unreachable is
/// refused `chat_host_unavailable` by the slot, before anything is written.
#[tokio::test]
async fn an_unreachable_attached_host_refuses_launches() {
    let data = tempfile::tempdir().unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    save(
        data.path(),
        &format!("http://127.0.0.1:{closed}"),
        "env-fake",
        ROOT_BEARER,
    );
    let host = AttachedHost::start(quick(data.path()));
    settles_on(&host, ChatHostStatus::Unreachable).await;
    let (_store, database) = crate::test_store::open().await;
    let slot = ticketry_launch::ChatHostSlot::new();
    slot.install(crate::launch_service::ChatRunHost::attached(
        host.clone(),
        database,
        None,
    ));
    assert!(matches!(
        slot.ready_host(),
        Err(ticketry_launch::RunHostError::Unavailable)
    ));
    host.shutdown().await;
}

#[tokio::test]
async fn a_stale_ready_endpoint_rechecks_identity_before_sending_a_credential() {
    let data = tempfile::tempdir().unwrap();
    let first = FakeServer::start().await;
    let second = FakeServer::start().await;
    first.state.auth.set_environment_id("first");
    second.state.auth.set_environment_id("second");
    save(data.path(), &first.origin(), "first", ROOT_BEARER);
    save(data.path(), &second.origin(), "second", ROOT_BEARER);
    let first_host = AttachedHost::start_for(quick(data.path()), "first".to_owned());
    let second_host = AttachedHost::start_for(quick(data.path()), "second".to_owned());
    settles_on(&first_host, ChatHostStatus::Ready).await;
    settles_on(&second_host, ChatHostStatus::Ready).await;
    let stale = first_host.endpoint().unwrap();
    let before = first.seen().len();
    first.state.auth.set_environment_id("replacement");
    assert!(stale.mint_pairing_token().await.is_err());
    settles_on(
        &first_host,
        ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged),
    )
    .await;
    let seen = first.seen();
    assert!(seen.len() > before);
    assert!(seen[before..].iter().all(|(_, authorized)| !authorized));
    assert_eq!(second_host.endpoint().unwrap().environment_id(), "second");
    first_host.shutdown().await;
    second_host.shutdown().await;
}

#[tokio::test]
async fn board_link_verifies_one_rpc_upgrade_without_an_orchestration_command() {
    use crate::linked_peer::LinkedPeerError;

    let data = tempfile::tempdir().unwrap();
    let server = FakeServer::start().await;
    server.state.auth.set_environment_id("env-user");
    save(data.path(), &server.origin(), "env-user", ROOT_BEARER);
    let mut config = quick(data.path());
    config.timing.poll_interval = Duration::from_secs(3600);
    let host = AttachedHost::start(config);
    settles_on(&host, ChatHostStatus::Ready).await;
    let startup_requests = server.seen().len();

    let ticket = "tk-tok-fake-board-ticket";
    let accepted = host.verify_board_link_ticket(ticket).await;
    assert_eq!(accepted, Ok(()));
    let rejected = host.verify_board_link_ticket("not-a-fake-ticket").await;
    assert_eq!(rejected, Err(LinkedPeerError::RpcFailed));

    // The attached endpoint stays Ready until it next polls. The one-shot
    // check still refuses either a changed environment or protocol.
    server.state.auth.set_environment_id("other-env");
    assert_eq!(
        host.verify_board_link_ticket(ticket).await,
        Err(LinkedPeerError::EnvironmentMismatch)
    );
    server.state.auth.set_environment_id("env-user");
    server.state.auth.set_protocol(T3_PIN.protocol + 1);
    assert_eq!(
        host.verify_board_link_ticket(ticket).await,
        Err(LinkedPeerError::IncompatibleProtocol)
    );
    let seen = server.seen();
    let paths: Vec<_> = seen[startup_requests..]
        .iter()
        .map(|(path, authorized)| {
            assert!(!authorized);
            path.as_str()
        })
        .collect();
    let descriptor = "/.well-known/t3/environment";
    assert_eq!(
        paths,
        [descriptor, "/ws", descriptor, "/ws", descriptor, descriptor]
    );
    assert_eq!(host.status(), ChatHostStatus::Ready);
    assert!(server.state.client_frames.lock().unwrap().is_empty());
    host.shutdown().await;
}
