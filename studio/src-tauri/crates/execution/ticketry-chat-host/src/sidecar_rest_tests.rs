use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;

use crate::chat_endpoint::ChatEndpoint;
use crate::host_config::{ChatHostConfig, RestTiming};
use crate::host_status::ChatHostStatus;
use crate::owed_chat_work::owes_chat_work;
use crate::sidecar_process::pid_alive;
use crate::supervisor::ChatHostSupervisor;
use crate::t3_store_activity::tests::write_store;
use crate::test_chat_fake::ChatFixture;
use crate::test_support::{eventually, FakeServer, FakeT3};
use crate::thread_snapshot::ThreadStanding;

const LIMIT: Duration = Duration::from_secs(10);

/// A supervised fake whose port is served only while its sidecar process
/// lives, as T3's is.
struct RestingFake {
    fake: Arc<FakeT3>,
    config: ChatHostConfig,
    _fixture: ChatFixture,
    server: tokio::task::JoinHandle<()>,
    serving: Arc<AtomicBool>,
}

impl Drop for RestingFake {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl RestingFake {
    async fn new() -> Self {
        let fake = Arc::new(FakeT3::new());
        let fixture = ChatFixture::start().await;
        let port = FakeServer::start().await.port();
        let mut config = fake.config(port).with_run_store(fixture.database.clone());
        config.timing.rest = Some(RestTiming {
            check_every: Duration::from_millis(50),
            unused_for: Duration::from_millis(100),
            unneeded_for: Duration::from_millis(100),
        });
        write_store(&config.t3_home(), "SELECT 1").await;
        let serving = Arc::new(AtomicBool::new(false));
        let server = tokio::spawn(serve_while_alive(fake.clone(), port, serving.clone()));
        Self {
            fake,
            config,
            _fixture: fixture,
            server,
            serving,
        }
    }

    fn start(&self) -> Arc<ChatHostSupervisor> {
        ChatHostSupervisor::start(self.config.clone())
    }

    fn sidecar_alive(&self) -> bool {
        newest_pid(&self.fake).is_some_and(pid_alive)
    }

    async fn rests(&self, supervisor: &ChatHostSupervisor) {
        // The fake server lets go of the port a little after its process died.
        let port_held = || std::net::TcpListener::bind(("127.0.0.1", self.config.port())).is_err();
        let resting = eventually(LIMIT, || {
            supervisor.is_resting()
                && !self.sidecar_alive()
                && !self.serving.load(Ordering::SeqCst)
                && port_held()
        });
        assert!(resting.await, "the unused sidecar never rested");
    }
}

fn newest_pid(fake: &FakeT3) -> Option<u32> {
    fake.read("pids").lines().last()?.trim().parse().ok()
}

async fn serve_while_alive(fake: Arc<FakeT3>, port: u16, serving: Arc<AtomicBool>) {
    let mut server = None;
    loop {
        let alive = newest_pid(&fake).is_some_and(pid_alive);
        if alive && server.is_none() {
            server = FakeServer::start_on(port).await;
        } else if !alive {
            server = None;
        }
        serving.store(server.is_some(), Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn an_unused_sidecar_rests_behind_an_unchanged_ready_host() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    assert!(eventually(LIMIT, || supervisor.endpoint().is_some()).await);
    let endpoint = supervisor.endpoint().unwrap();

    host.rests(&supervisor).await;
    assert_eq!(supervisor.status(), ChatHostStatus::Ready);
    let resting = supervisor.endpoint().expect("the endpoint stays published");
    assert!(Arc::ptr_eq(&endpoint, &resting));
    assert_eq!(supervisor.ready_epoch(), 1);
    supervisor.shutdown().await;
    assert_eq!(host.fake.serve_count(), 1, "quitting does not start it");
}

#[tokio::test]
async fn one_nobody_needed_since_it_came_up_rests_sooner_than_a_used_one() {
    let mut host = RestingFake::new().await;
    host.config.timing.rest = Some(RestTiming {
        check_every: Duration::from_millis(50),
        unused_for: Duration::from_secs(60),
        unneeded_for: Duration::from_millis(100),
    });
    let supervisor = host.start();
    host.rests(&supervisor).await;

    let endpoint = supervisor.endpoint().unwrap();
    assert_eq!(
        endpoint.thread_standing("present").await,
        ThreadStanding::Present
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        !supervisor.is_resting() && host.sidecar_alive(),
        "a use keeps it running for the whole of `unused_for`"
    );
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_call_from_this_process_wakes_it_and_gets_its_answer() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    host.rests(&supervisor).await;
    let endpoint = supervisor.endpoint().unwrap();

    assert_eq!(
        endpoint.thread_standing("present").await,
        ThreadStanding::Present
    );
    assert_eq!(host.fake.serve_count(), 2);
    assert_eq!(supervisor.ready_epoch(), 1, "a wake is not a new Ready");
    let signed_in = |line: &String| line.contains("auth session issue");
    assert_eq!(
        host.fake
            .invocations()
            .iter()
            .filter(|l| signed_in(l))
            .count(),
        2,
        "the session is kept: only the first start signed in"
    );
    host.rests(&supervisor).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_connection_from_outside_wakes_it_and_is_answered() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    host.rests(&supervisor).await;

    let url = format!("{}/.well-known/t3/environment", host.config.origin());
    let answer = tokio::time::timeout(LIMIT, reqwest::get(url))
        .await
        .unwrap()
        .unwrap();
    assert!(answer.status().is_success());
    assert_eq!(host.fake.serve_count(), 2);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn it_keeps_running_while_t3_has_work_or_a_client_of_its_own() {
    let host = RestingFake::new().await;
    write_store(
        &host.config.t3_home(),
        "INSERT INTO scheduled_tasks VALUES (1)",
    )
    .await;
    let supervisor = host.start();
    assert!(eventually(LIMIT, || supervisor.endpoint().is_some()).await);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!supervisor.is_resting() && host.sidecar_alive());

    write_store(&host.config.t3_home(), "DELETE FROM scheduled_tasks").await;
    host.rests(&supervisor).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn it_does_not_rest_in_the_middle_of_work_that_still_needs_it() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    let in_use = supervisor.use_sidecar();
    assert!(eventually(LIMIT, || supervisor.endpoint().is_some()).await);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!supervisor.is_resting() && host.sidecar_alive());

    drop(in_use);
    host.rests(&supervisor).await;
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_retry_while_resting_brings_the_host_up_again() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    host.rests(&supervisor).await;
    supervisor.restart();
    assert!(eventually(LIMIT, || host.fake.serve_count() == 2).await);
    assert!(eventually(LIMIT, || supervisor.ready_epoch() == 2).await);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn a_use_during_an_install_waits_for_the_install() {
    let host = RestingFake::new().await;
    let supervisor = host.start();
    host.rests(&supervisor).await;
    let hold = supervisor.hold();
    let caller = TcpStream::connect(("127.0.0.1", host.config.port()))
        .await
        .unwrap();
    assert!(eventually(LIMIT, || supervisor.status() != ChatHostStatus::Ready).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(host.fake.serve_count(), 1, "nothing starts while held");
    drop((hold, caller));
    supervisor.restart();
    assert!(eventually(LIMIT, || host.fake.serve_count() == 2).await);
    supervisor.shutdown().await;
}

#[tokio::test]
async fn an_unsettled_launch_is_owed_and_an_open_idle_chat_is_not() {
    let fixture = ChatFixture::start().await;
    let owes = async || owes_chat_work(&fixture.database, "env-fake").await.unwrap();
    assert!(!owes().await);
    let prepared = fixture.prepare("owed", "reply with ok").await.unwrap();
    assert!(owes().await, "prepared and not sent");
    fixture.launch(&prepared).await.unwrap();
    let state = |state: &str| {
        format!(
            "UPDATE agent_runs SET lifecycle_state = '{state}' WHERE id = '{}'",
            prepared.effect.agent_run_id
        )
    };
    for (lifecycle, owed) in [
        ("working", true),
        ("needs_input", true),
        ("turn_complete", false),
    ] {
        sea_orm::ConnectionTrait::execute_unprepared(&fixture.database, &state(lifecycle))
            .await
            .unwrap();
        assert_eq!(owes().await, owed, "{lifecycle}");
    }
}
