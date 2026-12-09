//! Plan S9: when the saved origin stops answering, or answers with another
//! environment, the host reads the descriptor on the ports of its search
//! range and adopts the first whose environment is the record's. The tests'
//! ranges hold only their own `FakeServer` ports (plan D19).

use chrono::Utc;

use super::*;
use crate::attached_server_record::write_record;
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_support::FakeServer;

const WAIT: Duration = Duration::from_secs(5);

fn searching(data_dir: &std::path::Path, range: RangeInclusive<u16>) -> AttachedHostConfig {
    let mut config = AttachedHostConfig::new(data_dir.to_path_buf(), None, range);
    config.timing = AttachedTiming {
        poll_interval: Duration::from_millis(20),
        auth_interval: Duration::from_secs(60),
    };
    config
}

fn save(data_dir: &std::path::Path, origin: &str, environment: &str) {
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
            bearer: BearerToken::new(ROOT_BEARER.to_owned()),
        },
    )
    .unwrap();
}

fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn settles_on(host: &AttachedHost, wanted: ChatHostStatus) {
    let mut status = host.subscribe_status();
    tokio::time::timeout(WAIT, status.wait_for(|status| *status == wanted))
        .await
        .unwrap_or_else(|_| panic!("never {wanted:?}; last {:?}", host.status()))
        .unwrap();
}

fn saved_origin(data_dir: &std::path::Path) -> String {
    read_record(data_dir).unwrap().unwrap().connection.origin
}

#[tokio::test]
async fn a_server_that_stopped_answering_is_found_on_another_port_and_saved() {
    let data = tempfile::tempdir().unwrap();
    let moved = FakeServer::start().await;
    moved.state.auth.set_environment_id("env-user");
    save(
        data.path(),
        &format!("http://127.0.0.1:{}", closed_port()),
        "env-user",
    );
    let host = AttachedHost::start(searching(data.path(), moved.port()..=moved.port()));
    settles_on(&host, ChatHostStatus::Ready).await;
    assert_eq!(host.endpoint().unwrap().origin(), moved.origin());
    assert_eq!(saved_origin(data.path()), moved.origin());
    host.shutdown().await;
}

/// Plan D20 holds through the search: the stranger on the saved port and
/// every port read during the search get no credential; only the adopted
/// server is signed in to.
#[tokio::test]
async fn another_environment_on_the_saved_port_is_left_for_the_record_s_server_elsewhere() {
    let data = tempfile::tempdir().unwrap();
    let stranger = FakeServer::start().await;
    stranger.state.auth.set_environment_id("env-someone-else");
    let moved = FakeServer::start().await;
    moved.state.auth.set_environment_id("env-user");
    save(data.path(), &stranger.origin(), "env-user");
    // The saved port is never searched, so the range holds only the moved
    // server's port: no other local listener is read.
    let host = AttachedHost::start(searching(data.path(), moved.port()..=moved.port()));
    settles_on(&host, ChatHostStatus::Ready).await;
    assert_eq!(host.endpoint().unwrap().origin(), moved.origin());
    assert_eq!(saved_origin(data.path()), moved.origin());
    for (path, authorized) in stranger.seen() {
        assert!(!authorized, "the stranger got a credential on {path}");
    }
    host.shutdown().await;
}

/// Review finding: a refusal on the saved port (another server took it
/// while T3 Code restarted) does not follow the sign-in to the port where
/// the user's server is found; the found server is signed in to afresh.
#[tokio::test]
async fn an_expiry_reported_on_the_old_port_does_not_follow_the_server_to_its_new_one() {
    use std::sync::atomic::Ordering;
    let data = tempfile::tempdir().unwrap();
    let first = FakeServer::start().await;
    first.state.auth.set_environment_id("env-user");
    let moved = FakeServer::start().await;
    moved.state.auth.set_environment_id("env-user");
    save(data.path(), &first.origin(), "env-user");
    let host = AttachedHost::start(searching(data.path(), moved.port()..=moved.port()));
    settles_on(&host, ChatHostStatus::Ready).await;
    first.state.unhealthy.store(true, Ordering::SeqCst);
    host.report_auth_expired(&BearerToken::new(ROOT_BEARER.to_owned()));
    tokio::time::timeout(WAIT, async {
        while saved_origin(data.path()) != moved.origin() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the moved server is adopted");
    settles_on(&host, ChatHostStatus::Ready).await;
    assert_eq!(host.endpoint().unwrap().origin(), moved.origin());
    host.shutdown().await;
}

#[tokio::test]
async fn a_search_that_finds_only_other_environments_adopts_nothing() {
    let data = tempfile::tempdir().unwrap();
    let stranger = FakeServer::start().await;
    stranger.state.auth.set_environment_id("env-someone-else");
    let saved = format!("http://127.0.0.1:{}", closed_port());
    save(data.path(), &saved, "env-user");
    let host = AttachedHost::start(searching(data.path(), stranger.port()..=stranger.port()));
    settles_on(&host, ChatHostStatus::Unreachable).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(host.status(), ChatHostStatus::Unreachable);
    assert_eq!(saved_origin(data.path()), saved);
    assert!(
        !stranger.seen().is_empty(),
        "the search read the descriptor"
    );
    for (path, authorized) in stranger.seen() {
        assert!(!authorized, "{path} carried a credential");
    }
    host.shutdown().await;
}

#[tokio::test]
async fn a_changed_server_with_no_match_in_range_stays_server_changed() {
    let data = tempfile::tempdir().unwrap();
    let stranger = FakeServer::start().await;
    stranger.state.auth.set_environment_id("env-someone-else");
    save(data.path(), &stranger.origin(), "env-user");
    let host = AttachedHost::start(searching(data.path(), stranger.port()..=stranger.port()));
    settles_on(
        &host,
        ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged),
    )
    .await;
    assert_eq!(saved_origin(data.path()), stranger.origin());
    host.shutdown().await;
}

/// A Disconnect while the search runs is never undone by the search.
#[tokio::test]
async fn a_disconnect_during_the_search_is_not_written_back() {
    let data = tempfile::tempdir().unwrap();
    let moved = FakeServer::start().await;
    moved.state.auth.set_environment_id("env-user");
    let saved = format!("http://127.0.0.1:{}", closed_port());
    save(data.path(), &saved, "env-user");
    let record = read_record(data.path()).unwrap().unwrap();
    crate::attached_server_record::delete_record(data.path()).unwrap();
    let config = searching(data.path(), moved.port()..=moved.port());
    let mut last_auth = None;
    assert!(!adopt_moved_server(&config, &record, &mut last_auth, &Mutex::new(None)).await);
    assert!(
        read_record(data.path()).unwrap().is_none(),
        "the record stays deleted"
    );
}
