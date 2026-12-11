//! The recovery loop on its own, against a fake owning Mac's public
//! descriptor: the check is the descriptor read `board_chat::check_version`
//! ends in, and it never carries a credential to that Mac. The mount here
//! carries out only the registry half of `select_view::select_for`; the app
//! path (`show_unavailable` starting the task, `AppRecovery`, `select_for`,
//! the route guard's show) is covered in `remote_chat_app_tests.rs`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ticketry_chat_host::{
    preflight_remote_chat_view, RemoteChatViewPreflight, RouteVerdict, T3_PIN,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::agent_chat::views::{BoundRoute, GuardStep};
use crate::native_terminal::frames::NativeTerminalFrame;

const RUN: &str = "board:mini:run-1";
const THREAD: &str = "thread-1";
const ENVIRONMENT: &str = "mini";
const QUICK: Duration = Duration::from_millis(20);

/// The other Mac's T3 Code: only its public descriptor, whose protocol the
/// test changes. It fails the test if a request ever carries a credential.
struct FakeLinkedPeer {
    origin: String,
    protocol: Arc<AtomicU32>,
    credential_seen: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl FakeLinkedPeer {
    async fn start(protocol: u32) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let protocol = Arc::new(AtomicU32::new(protocol));
        let credential_seen = Arc::new(AtomicBool::new(false));
        let (answer, seen) = (protocol.clone(), credential_seen.clone());
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut bytes = [0; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut bytes).await {
                        Ok(0) | Err(_) => break,
                        Ok(count) => request.extend_from_slice(&bytes[..count]),
                    }
                }
                let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if request.contains("authorization:") || request.contains("cookie:") {
                    seen.store(true, Ordering::SeqCst);
                }
                let body = serde_json::json!({
                    "environmentId": ENVIRONMENT,
                    "serverVersion": "0.1.15",
                    "orchestrationProtocolVersion": answer.load(Ordering::SeqCst),
                    "databaseMigration": T3_PIN.migration,
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        Self {
            origin,
            protocol,
            credential_seen,
            task,
        }
    }

    fn report_protocol(&self, protocol: u32) {
        self.protocol.store(protocol, Ordering::SeqCst);
    }
}

impl Drop for FakeLinkedPeer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct FakeHost {
    views: Mutex<ChatViews>,
    peer_origin: String,
    emitted: Mutex<Vec<(String, u64, ChatTabState)>>,
}

impl FakeHost {
    fn new(peer: &FakeLinkedPeer) -> Self {
        Self {
            views: Mutex::default(),
            peer_origin: peer.origin.clone(),
            emitted: Mutex::default(),
        }
    }

    fn states(&self) -> Vec<(u64, ChatTabState)> {
        let emitted = self.emitted.lock().unwrap();
        emitted
            .iter()
            .map(|(run, counter, state)| {
                assert_eq!(run, RUN);
                (*counter, *state)
            })
            .collect()
    }

    /// What `show_unavailable` leaves: the selection refused and armed.
    fn refuse(&self, counter: u64, state: ChatTabState) -> u64 {
        let mut views = self.views.lock().unwrap();
        views.select_unavailable(counter);
        views.arm_recovery(RUN, counter, state).expect("armed")
    }
}

impl RecoveryHost for FakeHost {
    fn views(&self) -> MutexGuard<'_, ChatViews> {
        self.views.lock().unwrap()
    }

    fn check(&self, _run_id: &str) -> impl Future<Output = RemoteVersionCheck> + Send {
        let origin = self.peer_origin.clone();
        async move {
            match preflight_remote_chat_view(&origin, ENVIRONMENT, THREAD).await {
                Ok(RemoteChatViewPreflight::Compatible { .. }) => RemoteVersionCheck::Compatible,
                Ok(RemoteChatViewPreflight::VersionMismatch { .. }) => RemoteVersionCheck::Mismatch,
                Err(_) => RemoteVersionCheck::Unknown,
            }
        }
    }

    fn mount(
        &self,
        run_id: &str,
        counter: u64,
        generation: u64,
    ) -> impl Future<Output = ()> + Send {
        let mounted = {
            let mut views = self.views.lock().unwrap();
            views.recovery_matches(run_id, counter, generation)
                && views
                    .select_bound(
                        run_id,
                        THREAD,
                        counter,
                        BoundRoute {
                            environment_id: ENVIRONMENT.to_owned(),
                            origin: self.peer_origin.clone(),
                            thread_path: format!("/{ENVIRONMENT}/{THREAD}"),
                            remote: None,
                        },
                    )
                    .is_some()
        };
        if mounted {
            self.emit(run_id, counter, ChatTabState::Loading);
        }
        async {}
    }

    fn emit(&self, run_id: &str, counter: u64, state: ChatTabState) {
        self.emitted
            .lock()
            .unwrap()
            .push((run_id.to_owned(), counter, state));
    }
}

fn frame() -> NativeTerminalFrame {
    NativeTerminalFrame {
        x: 12.0,
        y: 40.0,
        width: 800.0,
        height: 600.0,
        viewport_width: 812.0,
        viewport_height: 640.0,
    }
}

async fn eventually(mut probe: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !probe() {
        assert!(Instant::now() < deadline, "timed out");
        tokio::time::sleep(QUICK).await;
    }
}

#[tokio::test]
async fn a_selected_mismatch_goes_live_on_its_own_once_the_peer_reports_the_pinned_protocol() {
    let peer = FakeLinkedPeer::start(T3_PIN.protocol + 1).await;
    let host = Arc::new(FakeHost::new(&peer));
    let generation = host.refuse(7, ChatTabState::RemoteVersionMismatchNoExternal);
    // The page placed its frame right after the refused select resolved.
    assert_eq!(host.views().place(RUN, frame()), None);

    let task = tokio::spawn({
        let host = host.clone();
        async move {
            let shown = ChatTabState::RemoteVersionMismatchNoExternal;
            recover(host.as_ref(), RUN, 7, generation, shown, QUICK).await;
        }
    });
    // Still another protocol, but now verified: Open in T3 Code is offered.
    eventually(|| !host.states().is_empty()).await;
    assert_eq!(host.states(), [(7, ChatTabState::RemoteVersionMismatch)]);
    assert!(host.views().selected().is_none(), "nothing mounted yet");

    peer.report_protocol(T3_PIN.protocol);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("recovery mounts once compatible")
        .unwrap();

    // Mounted for the very same selection, with the page's frame.
    let label = {
        let views = host.views();
        assert_eq!(
            views.selected().map(|s| (s.run_id.as_str(), s.counter)),
            Some((RUN, 7))
        );
        views.view_for_run(RUN).unwrap().label.clone()
    };
    // The route guard's next sample of the loaded thread shows it and reports Live.
    let showing = {
        let mut views = host.views();
        assert_eq!(
            views.decide(&label, RouteVerdict::Live, Instant::now()),
            Some((GuardStep::Show, None))
        );
        views
            .begin_show(&label, 7)
            .expect("shown at the kept frame")
    };
    assert_eq!((showing.frame.x, showing.frame.width), (12.0, 800.0));
    host.emit(&showing.run_id, 7, ChatTabState::Live);
    assert_eq!(
        host.states(),
        [
            (7, ChatTabState::RemoteVersionMismatch),
            (7, ChatTabState::Loading),
            (7, ChatTabState::Live),
        ]
    );
    assert!(!peer.credential_seen.load(Ordering::SeqCst));
}

#[tokio::test]
async fn leaving_the_tab_or_selecting_another_ends_the_recovery_without_a_mount() {
    let peer = FakeLinkedPeer::start(T3_PIN.protocol).await;
    let host = FakeHost::new(&peer);
    let shown = ChatTabState::RemoteVersionMismatch;

    let generation = host.refuse(3, shown);
    assert_eq!(host.views().deselect(RUN, 3), None);
    recover(&host, RUN, 3, generation, shown, QUICK).await;

    let generation = host.refuse(4, shown);
    host.views().select("another-run", "thread-x", 5).unwrap();
    recover(&host, RUN, 4, generation, shown, QUICK).await;

    let generation = host.refuse(6, shown);
    assert_eq!(host.views().reset(), vec!["agent-chat-1".to_owned()]);
    recover(&host, RUN, 6, generation, shown, QUICK).await;

    assert!(host.states().is_empty());
    assert!(host.views().view_for_run(RUN).is_none());
}

#[test]
fn only_the_newest_mismatched_selection_waits_and_a_retry_replaces_it() {
    let mut views = ChatViews::default();
    views.select_unavailable(2);
    assert_eq!(
        views.arm_recovery(RUN, 2, ChatTabState::HostUnreachable),
        None
    );
    assert_eq!(
        views.arm_recovery(RUN, 1, ChatTabState::RemoteVersionMismatch),
        None
    );
    let first = views
        .arm_recovery(RUN, 2, ChatTabState::RemoteVersionMismatch)
        .unwrap();
    // Retry: close, then a new select that is refused again.
    assert_eq!(views.remove(RUN), None);
    assert!(!views.recovery_matches(RUN, 2, first));
    views.select_unavailable(3);
    let second = views
        .arm_recovery(RUN, 3, ChatTabState::RemoteVersionMismatch)
        .unwrap();
    assert_ne!(first, second);
    assert!(views.recovery_matches(RUN, 3, second));
    assert!(!views.recovery_report(RUN, 3, second, ChatTabState::RemoteVersionMismatch));
    assert!(views.recovery_report(
        RUN,
        3,
        second,
        ChatTabState::RemoteVersionMismatchNoExternal
    ));
}
