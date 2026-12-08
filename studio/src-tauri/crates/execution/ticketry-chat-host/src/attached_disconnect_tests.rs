use std::sync::atomic::Ordering;

use chrono::Utc;
use serde_json::json;

use super::*;
use crate::attached_host::AttachedHostConfig;
use crate::attached_server_record::{read_record, write_record, AttachedConnection, AttachedServerRecord};
use crate::pin::T3_PIN;
use crate::run_server_names::RunServerNames;
use crate::secret::BearerToken;
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_chat_fake::ChatFixture;

fn save(data_dir: &Path, origin: &str) {
    let now = Utc::now();
    write_record(
        data_dir,
        &AttachedServerRecord {
            connection: AttachedConnection {
                origin: origin.to_owned(),
                environment_id: "env-fake".to_owned(),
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

async fn ready_host(data_dir: &Path) -> std::sync::Arc<AttachedHost> {
    let mut config = AttachedHostConfig::new(data_dir.to_path_buf(), None, 1..=0);
    config.timing.poll_interval = Duration::from_millis(20);
    let host = AttachedHost::start(config);
    let mut status = host.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("Ready")
    .unwrap();
    host
}

/// Plan S6: Disconnect on a Ready host removes this install's run servers
/// only, deletes the record, and the host reads Off.
#[tokio::test]
async fn disconnect_removes_only_this_installs_run_servers_and_the_record() {
    let data = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let fixture = ChatFixture::start().await;
    save(data.path(), &fixture.server.origin());
    let ours = RunServerNames::attached_for(data.path()).name(1);
    let theirs = RunServerNames::attached_for(other.path()).name(2);
    {
        let mut servers = fixture.chat.ticket.servers.lock().unwrap();
        for name in [ours.as_str(), theirs.as_str(), "ticketry-r3", "user-server"] {
            servers.insert(name.to_owned(), json!({"enabled": false}));
        }
    }
    let host = ready_host(data.path()).await;

    let done = disconnect_attached_server(data.path(), Some(&host))
        .await
        .unwrap();

    assert!(done.removed_run_servers);
    let mut left: Vec<String> = fixture
        .chat
        .ticket
        .servers
        .lock()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    left.sort();
    let mut expected = vec![theirs, "ticketry-r3".to_owned(), "user-server".to_owned()];
    expected.sort();
    assert_eq!(left, expected);
    assert_eq!(fixture.chat.ticket.removes.load(Ordering::SeqCst), 1);
    assert!(read_record(data.path()).unwrap().is_none());
    let mut status = host.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|status| *status == ChatHostStatus::Off),
    )
    .await
    .expect("Off once the record is gone")
    .unwrap();
    host.shutdown().await;
}

/// With no Ready host (a built-in launch, or the server down) nothing is
/// sent, and the record is still deleted.
#[tokio::test]
async fn disconnect_without_a_ready_host_only_deletes_the_record() {
    let data = tempfile::tempdir().unwrap();
    let fixture = ChatFixture::start().await;
    save(data.path(), &fixture.server.origin());
    let before = fixture.server.requests().len();

    let done = disconnect_attached_server(data.path(), None).await.unwrap();

    assert!(!done.removed_run_servers);
    assert!(read_record(data.path()).unwrap().is_none());
    assert_eq!(fixture.server.requests().len(), before);
}
