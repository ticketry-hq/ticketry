//! overhaul-939: with the mode and sign-in saved, a restarted Ticketry's
//! ticket run starts on the user's own server under this install's tagged
//! run-server name and never writes the server-wide thread-continuation
//! setting (plan D12, D13).

use chrono::Utc;

use super::*;
use crate::attached_server_record::write_record;
use crate::host_access::HostAccess;
use crate::launch_service::ChatRunHost;
use crate::server_mode::{read_server_mode, write_server_mode, ServerMode};
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_chat_fake::ChatFixture;

/// The attached host a start builds from the saved files, once Ready.
async fn host_from_files(data_dir: &std::path::Path) -> Arc<AttachedHost> {
    assert_eq!(read_server_mode(data_dir), ServerMode::Attached);
    let mut config = AttachedHostConfig::new(data_dir.to_path_buf(), None, 1..=0);
    config.timing.poll_interval = Duration::from_millis(20);
    let host = AttachedHost::start(config);
    let mut status = host.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("Ready on the saved server")
    .unwrap();
    host
}

#[tokio::test]
async fn overhaul_939_a_ticket_run_after_a_restart_uses_a_tagged_server_and_leaves_server_settings_alone() {
    let data = tempfile::tempdir().unwrap();
    let mut fixture = ChatFixture::start_ticketed().await;
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    let now = Utc::now();
    write_record(
        data.path(),
        &AttachedServerRecord {
            connection: AttachedConnection {
                origin: fixture.server.origin(),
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

    // The first launch, then the restart: a new host from the same files.
    host_from_files(data.path()).await.shutdown().await;
    let attached = host_from_files(data.path()).await;
    let authority = fixture.host.ticket_authority.clone();
    fixture.host = Arc::new(ChatRunHost::with_access(
        HostAccess::Attached(attached.clone()),
        fixture.database.clone(),
        authority,
    ));
    fixture.host.names.set();

    let prepared = fixture.prepare_ticket("req-attached").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();

    let tagged = RunServerNames::attached_for(data.path()).name(1);
    assert!(tagged.starts_with("tk") && tagged.ends_with("r1"), "{tagged}");
    let requests = fixture.server.requests();
    let create = &requests
        .iter()
        .find(|(_, payload)| payload["type"] == "thread.create")
        .expect("a thread was created")
        .1;
    let servers = create["toolOverrides"]["mcpServers"].as_object().unwrap();
    assert_eq!(servers.keys().collect::<Vec<_>>(), [&tagged]);
    for (_, payload) in &requests {
        assert!(
            !payload.to_string().contains("continueThreadsAfterServerUpdate"),
            "a server-wide setting was written: {payload}"
        );
    }
    attached.shutdown().await;
}
