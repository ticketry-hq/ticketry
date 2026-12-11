//! A remote chat that cannot be shown, through the app on Tauri's mock
//! runtime: `control::select` -> `board_chat::resolve` -> `show_unavailable`
//! -> the recovery task `start` spawns -> `AppRecovery` (`check_version`, then
//! `select_for` with the recovery's generation) -> the route guard's
//! `show_if_current`. Only the linked route's lookups are a fixture
//! (`board_chat::fixture`: the route row, this Mac's session and a fake owning
//! Mac). The mock runtime runs no page, so the test supplies the route guard's
//! Live sample; states are read from the events the main page receives.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::test::MockRuntime;
use tauri::{AppHandle, Listener, Manager};
use ticketry_chat_host::{LinkedPeerError, RouteVerdict};

use crate::agent_chat::control;
use crate::agent_chat::route_guard::{show_if_current, AGENT_CHAT_STATE_EVENT};
use crate::agent_chat::state::{AgentChatState, ChatEndpointSource};
use crate::agent_chat::views::GuardStep;
use crate::desktop::board_chat::fixture::{FakeOwningMac, LinkedRouteFixture, PeerAnswer};
use crate::desktop::child_webview_harness::{app_with_chat_child, ChildWebviews};
use crate::native_terminal::frames::NativeTerminalFrame;

const RUN: &str = "board:mini:run-1";
const MISMATCH: &str = "remote-version-mismatch";
const UNREACHABLE: &str = "host-unreachable";

struct RemoteChatApp {
    app: ChildWebviews,
    states: Arc<Mutex<Vec<(u64, String)>>>,
}

impl RemoteChatApp {
    fn start(answer: PeerAnswer) -> Self {
        let app = app_with_chat_child(
            |builder| {
                builder
                    .manage(AgentChatState::with_source(Some(
                        ChatEndpointSource::Supervised(OnceLock::new()),
                    )))
                    .manage(LinkedRouteFixture::new(answer))
            },
            tauri::generate_handler![],
        );
        // No page runs on the mock runtime, so the route guard task would only
        // time out: the test takes its place and the task is never started.
        let handle = app.main.app_handle();
        assert!(handle.state::<AgentChatState>().claim_guard_start());
        let states = Arc::new(Mutex::new(Vec::new()));
        let sink = states.clone();
        app.main.listen(AGENT_CHAT_STATE_EVENT, move |event| {
            let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
            assert_eq!(payload["runId"], RUN);
            sink.lock().unwrap().push((
                payload["selection"].as_u64().unwrap(),
                payload["state"].as_str().unwrap().to_owned(),
            ));
        });
        Self { app, states }
    }

    fn handle(&self) -> &AppHandle<MockRuntime> {
        self.app.main.app_handle()
    }

    fn peer(&self) -> Arc<FakeOwningMac> {
        self.handle().state::<LinkedRouteFixture>().peer.clone()
    }

    fn states(&self) -> Vec<(u64, String)> {
        self.states.lock().unwrap().clone()
    }

    async fn select(&self, counter: u64) {
        control::select(self.handle(), RUN, counter).await.unwrap();
    }

    /// The page places its frame once the select resolves.
    fn place(&self) {
        let frame = NativeTerminalFrame {
            x: 12.0,
            y: 40.0,
            width: 800.0,
            height: 600.0,
            viewport_width: 812.0,
            viewport_height: 640.0,
        };
        control::place(self.handle(), RUN, frame).unwrap();
    }

    async fn wait_for_states(&self, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.states().len() < count {
            assert!(
                Instant::now() < deadline,
                "timed out with {:?}",
                self.states()
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn wait_until(&self, what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Several re-check intervals pass.
    async fn let_rechecks_run(&self) {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    fn recovering(&self, counter: u64) -> bool {
        let state = self.handle().state::<AgentChatState>();
        let recovering = state.views().is_recovering(RUN, counter);
        recovering
    }

    /// What the route guard does with a Live sample of the selected view.
    fn guard_sees_live(&self, counter: u64) {
        let state = self.handle().state::<AgentChatState>();
        let label = {
            let mut views = state.views();
            let label = views.view_for_run(RUN).expect("mounted").label.clone();
            assert_eq!(
                views.decide(&label, RouteVerdict::Live, Instant::now()),
                Some((GuardStep::Show, None))
            );
            label
        };
        let webview = self.handle().get_webview(&label).expect("the chat view");
        show_if_current(self.handle(), &webview, &label, counter);
    }
}

fn state(counter: u64, name: &str) -> (u64, String) {
    (counter, name.to_owned())
}

#[tokio::test]
async fn a_selected_mismatch_mounts_and_goes_live_on_its_own_once_the_owning_mac_is_compatible() {
    let chat = RemoteChatApp::start(PeerAnswer::OtherProtocol);
    let peer = chat.peer();

    chat.select(7).await;
    chat.place();
    assert_eq!(chat.states(), [state(7, MISMATCH)]);
    assert!(chat.recovering(7), "show_unavailable started the recovery");

    // While the versions differ the task only re-reads the descriptor.
    chat.wait_until("two re-checks", || peer.preflights() >= 2)
        .await;
    assert_eq!(peer.pairings(), 1, "a re-check never pairs");
    assert_eq!(chat.states(), [state(7, MISMATCH)]);

    // The owning Mac updates. The page sends nothing: no select, no Retry.
    peer.answer(PeerAnswer::Compatible);
    chat.wait_for_states(2).await;
    assert_eq!(chat.states(), [state(7, MISMATCH), state(7, "loading")]);
    assert_eq!(peer.pairings(), 2, "the mount paired once");
    {
        let state = chat.handle().state::<AgentChatState>();
        let views = state.views();
        let selected = views.selected().expect("the same selection is mounted");
        assert_eq!((selected.run_id.as_str(), selected.counter), (RUN, 7));
        let view = views.view_for_run(RUN).unwrap();
        assert!(view.route.as_ref().unwrap().remote.is_some());
    }

    chat.guard_sees_live(7);
    assert_eq!(
        chat.states(),
        [state(7, MISMATCH), state(7, "loading"), state(7, "live")]
    );
    assert!(!chat.recovering(7));
}

#[tokio::test]
async fn a_recovery_whose_pairing_is_then_refused_shows_host_unreachable() {
    let chat = RemoteChatApp::start(PeerAnswer::OtherProtocol);
    chat.select(3).await;
    assert_eq!(chat.states(), [state(3, MISMATCH)]);

    // The descriptor matches, but the view session cannot be paired.
    chat.peer()
        .answer(PeerAnswer::PairingFails(LinkedPeerError::ExchangeFailed));
    chat.wait_for_states(2).await;
    assert_eq!(chat.states(), [state(3, MISMATCH), state(3, UNREACHABLE)]);
    assert!(!chat.recovering(3), "Retry is the way back now");
    let checks = chat.peer().preflights();
    chat.let_rechecks_run().await;
    assert_eq!(chat.peer().preflights(), checks, "the task ended");
}

#[tokio::test]
async fn a_recovery_mount_that_fails_after_pairing_shows_host_unreachable() {
    let chat = RemoteChatApp::start(PeerAnswer::OtherProtocol);
    chat.select(4).await;

    // Paired, but the endpoint has no thread for the run: select_for fails.
    chat.peer().answer(PeerAnswer::PairsWithoutThread);
    chat.wait_for_states(2).await;
    assert_eq!(chat.states(), [state(4, MISMATCH), state(4, UNREACHABLE)]);
    let state = chat.handle().state::<AgentChatState>();
    assert!(state.views().view_for_run(RUN).is_none());
}

#[tokio::test]
async fn leaving_the_mismatched_tab_ends_the_recovery_without_a_mount() {
    let chat = RemoteChatApp::start(PeerAnswer::OtherProtocol);
    chat.select(5).await;
    control::deselect(chat.handle(), RUN, 5).unwrap();
    chat.peer().answer(PeerAnswer::Compatible);
    chat.let_rechecks_run().await;
    assert_eq!(chat.states(), [state(5, MISMATCH)]);
    assert_eq!(chat.peer().pairings(), 1);
    let state = chat.handle().state::<AgentChatState>();
    assert!(state.views().view_for_run(RUN).is_none());
}

/// The person leaves the tab while the recovery's own select is pairing: the
/// late answer, a view or a refusal, is dropped by `select_for` and
/// `show_unavailable`, which re-check that the recovery still owns the tab.
#[tokio::test]
async fn leaving_the_tab_while_the_recovery_pairs_drops_its_late_answer() {
    for late in [
        PeerAnswer::Compatible,
        PeerAnswer::PairingFails(LinkedPeerError::ExchangeFailed),
    ] {
        let chat = RemoteChatApp::start(PeerAnswer::OtherProtocol);
        let peer = chat.peer();
        chat.select(6).await;
        peer.hold_pairing();
        peer.answer(PeerAnswer::Compatible);
        chat.wait_until("the recovery's pairing", || peer.pairings() == 2)
            .await;

        control::deselect(chat.handle(), RUN, 6).unwrap();
        peer.answer(late);
        peer.release_pairing();
        chat.let_rechecks_run().await;

        assert_eq!(chat.states(), [state(6, MISMATCH)], "{late:?}");
        let state = chat.handle().state::<AgentChatState>();
        let views = state.views();
        assert!(views.selected().is_none(), "{late:?}");
        assert!(views.view_for_run(RUN).is_none(), "{late:?}");
    }
}

#[tokio::test]
async fn an_unreachable_or_failed_owning_mac_selects_to_host_unreachable() {
    let chat = RemoteChatApp::start(PeerAnswer::Compatible);
    let errors = [
        LinkedPeerError::Unreachable,
        LinkedPeerError::EnvironmentMismatch,
        LinkedPeerError::ExchangeFailed,
        LinkedPeerError::PairingRefused,
        LinkedPeerError::RpcFailed,
    ];
    let mut expected = Vec::new();
    for (counter, error) in (1..).zip(errors) {
        chat.peer().answer(PeerAnswer::Refuses(error));
        chat.select(counter).await;
        expected.push(state(counter, UNREACHABLE));
        assert_eq!(chat.states(), expected, "{error:?}");
        assert!(!chat.recovering(counter), "{error:?}");
    }
    assert_eq!(chat.peer().pairings(), errors.len());

    // A route that can no longer be used (departed, no pair, signed out).
    chat.handle()
        .state::<LinkedRouteFixture>()
        .set_routable(false);
    chat.select(10).await;
    expected.push(state(10, UNREACHABLE));
    assert_eq!(chat.states(), expected);

    // Nothing waits on an unreachable Mac: only Retry selects again.
    chat.let_rechecks_run().await;
    assert_eq!(chat.peer().preflights(), 0);

    // Retry once the Mac answers: the same tab mounts.
    chat.handle()
        .state::<LinkedRouteFixture>()
        .set_routable(true);
    chat.peer().answer(PeerAnswer::Compatible);
    chat.select(11).await;
    expected.push(state(11, "loading"));
    assert_eq!(chat.states(), expected);
}
