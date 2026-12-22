//! overhaul-939: with the mode and sign-in saved, a restarted Ticketry's
//! ticket run starts on the user's own server under this install's tagged
//! run-server name and never writes the server-wide thread-continuation
//! setting (plan D12, D13). overhaul-940: a server that went down and came
//! back on another port is found again, with no new link (plan S9).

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
    host_searching(data_dir, 1..=0).await
}

/// As `host_from_files`, searching `range` for a moved server.
async fn host_searching(data_dir: &std::path::Path, range: RangeInclusive<u16>) -> Arc<AttachedHost> {
    let host = start_searching(data_dir, range);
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

fn start_searching(data_dir: &std::path::Path, range: RangeInclusive<u16>) -> Arc<AttachedHost> {
    assert_eq!(read_server_mode(data_dir), ServerMode::Attached);
    let mut config = AttachedHostConfig::new(data_dir.to_path_buf(), None, range);
    config.timing.poll_interval = Duration::from_millis(20);
    AttachedHost::start(config)
}

fn record_at(origin: String) -> AttachedServerRecord {
    let now = Utc::now();
    AttachedServerRecord {
        connection: AttachedConnection {
            origin,
            environment_id: "env-fake".to_owned(),
            server_version: "0.1.14".to_owned(),
            protocol: T3_PIN.protocol,
            scopes: Vec::new(),
            expires_at: now + chrono::Duration::days(30),
            connected_at: now,
        },
        bearer: BearerToken::new(ROOT_BEARER.to_owned()),
    }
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

/// [overhaul-940] (plan S9): with the server down a Chat launch is refused
/// `chat_host_unavailable` (the slot's `Unavailable`); when the server
/// returns on another port inside the search range it is found and saved,
/// and the next launch runs there with no new link. The open chat tab's
/// rebuild on the new origin is the desktop's (S5,
/// `chat_views_are_rebuilt_when_the_ready_origin_moves` in
/// `ticketry-desktop`).
#[tokio::test]
async fn overhaul_940_a_server_back_on_another_port_is_found_and_the_next_launch_runs_without_a_new_link() {
    use std::sync::atomic::Ordering;
    let data = tempfile::tempdir().unwrap();
    let mut fixture = ChatFixture::start_ticketed().await;
    fixture.server.state.unhealthy.store(true, Ordering::SeqCst);
    let old_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    write_record(data.path(), &record_at(format!("http://127.0.0.1:{old_port}"))).unwrap();

    let port = fixture.server.port();
    let attached = start_searching(data.path(), port..=port);
    let mut status = attached.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|status| *status == ChatHostStatus::Unreachable),
    )
    .await
    .expect("Unreachable while the server is down")
    .unwrap();
    let slot = ticketry_launch::ChatHostSlot::new();
    slot.install(ChatRunHost::attached(attached.clone(), fixture.database.clone(), None));
    assert!(matches!(
        slot.ready_host(),
        Err(ticketry_launch::RunHostError::Unavailable)
    ));

    fixture.server.state.unhealthy.store(false, Ordering::SeqCst);
    tokio::time::timeout(
        Duration::from_secs(5),
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("Ready on the server's new port")
    .unwrap();
    assert!(slot.ready_host().is_ok());
    let saved = crate::attached_server_record::read_record(data.path()).unwrap().unwrap();
    assert_eq!(saved.connection.origin, fixture.server.origin());
    assert_eq!(saved.bearer.expose_for_header(), ROOT_BEARER, "no new link");

    let authority = fixture.host.ticket_authority.clone();
    fixture.host = Arc::new(ChatRunHost::with_access(
        HostAccess::Attached(attached.clone()),
        fixture.database.clone(),
        authority,
    ));
    fixture.host.names.set();
    let prepared = fixture.prepare_ticket("req-moved").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    assert!(fixture
        .server
        .requests()
        .iter()
        .any(|(_, payload)| payload["type"] == "thread.create"));
    attached.shutdown().await;
}

/// CDN-3649: a live ticket run on the user's own server is renamed there,
/// with the same single `thread.metadata.update` as on the built-in host.
#[tokio::test]
async fn a_live_run_on_the_attached_server_is_renamed_there_once() {
    let data = tempfile::tempdir().unwrap();
    let mut fixture = ChatFixture::start_ticketed().await;
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    write_record(data.path(), &record_at(fixture.server.origin())).unwrap();
    let attached = host_from_files(data.path()).await;
    let authority = fixture.host.ticket_authority.clone();
    fixture.host = Arc::new(ChatRunHost::with_access(
        HostAccess::Attached(attached.clone()),
        fixture.database.clone(),
        authority,
    ));
    fixture.host.names.set();
    let (run, thread) =
        crate::thread_retitle::tests::live_ticket_run(&fixture, "req-attached-retitle").await;

    let title = "CODING-7 \u{b7} Title the thread \u{b7} Review";
    ticketry_launch::RunHost::retitle(&*fixture.host, &run, title)
        .await
        .unwrap();

    let sent = crate::thread_retitle::tests::renames(&fixture);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["threadId"], thread.as_str());
    assert_eq!(sent[0]["title"], title);
    attached.shutdown().await;
}

/// CDN-3658: a chat closed on the user's own server is settled there, on the
/// run's own environment, once that server is Ready.
#[tokio::test]
async fn a_chat_closed_on_the_attached_server_is_settled_there() {
    let data = tempfile::tempdir().unwrap();
    let mut fixture = ChatFixture::start().await;
    write_server_mode(data.path(), ServerMode::Attached).unwrap();
    write_record(data.path(), &record_at(fixture.server.origin())).unwrap();
    let attached = host_from_files(data.path()).await;
    let authority = fixture.host.ticket_authority.clone();
    fixture.host = Arc::new(ChatRunHost::with_access(
        HostAccess::Attached(attached.clone()),
        fixture.database.clone(),
        authority,
    ));
    fixture.host.names.set();
    let prepared = fixture.prepare("close", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id;
    let thread = fixture
        .text(&format!("SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"))
        .await
        .unwrap();

    ticketry_runs::close_chat_run(&fixture.database, &run)
        .await
        .unwrap();
    crate::launch_recovery::ChatLaunchRecovery::new(fixture.host.clone())
        .pass()
        .await;

    let settles: Vec<_> = fixture
        .server
        .requests()
        .into_iter()
        .map(|(_, payload)| payload)
        .filter(|payload| payload["type"] == "thread.settle")
        .collect();
    assert_eq!(settles.len(), 1, "{settles:?}");
    assert_eq!(settles[0]["threadId"], thread.as_str());
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_thread_settle_journal")
            .await
            .as_deref(),
        Some("settled")
    );
    attached.shutdown().await;
}
