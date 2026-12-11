//! Test double for a Board chat's linked route: the route row, this Mac's
//! session and a fake owning Mac whose answers a test changes. Managed on a
//! mock app, it replaces only `linked_route`'s database, pair-file and
//! attached-host lookups; `resolve`, `check_version` and everything that
//! calls them run unchanged.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ticketry_chat_host::{ChatEndpoint, DevEndpoint, LinkedPeerError, RemoteChatViewPreflight};
use ticketry_runs::BoardChatRoute;

use super::{LinkedChatPeer, LinkedRoute, RouteFailure};

pub(crate) const FIXTURE_ENVIRONMENT: &str = "mini";
pub(crate) const FIXTURE_THREAD: &str = "thread-on-the-mini";
const FIXTURE_ORIGIN: &str = "http://127.0.0.1:47399";

/// How the owning Mac answers each call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PeerAnswer {
    /// Another protocol: pairing is refused, the descriptor reports a mismatch
    /// and the external thread address is verified.
    OtherProtocol,
    /// The pinned protocol: the descriptor is compatible and pairing succeeds.
    Compatible,
    /// The descriptor is compatible, but pairing then fails with this error.
    PairingFails(LinkedPeerError),
    /// The view session pairs, but the endpoint knows no thread for the run.
    PairsWithoutThread,
    /// Every call fails with this error.
    Refuses(LinkedPeerError),
}

pub(crate) struct FakeOwningMac {
    answer: Mutex<PeerAnswer>,
    endpoint_dir: tempfile::TempDir,
    pairings: AtomicUsize,
    preflights: AtomicUsize,
    /// While set, a pairing waits here; the answer is read once it is let go.
    held: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

impl FakeOwningMac {
    pub(crate) fn answer(&self, answer: PeerAnswer) {
        *self.answer.lock().unwrap() = answer;
    }

    /// Holds the next pairings until [`Self::release_pairing`].
    pub(crate) fn hold_pairing(&self) {
        *self.held.lock().unwrap() = Some(Arc::new(tokio::sync::Notify::new()));
    }

    /// Lets a held pairing answer with whatever [`Self::answer`] says now.
    pub(crate) fn release_pairing(&self) {
        if let Some(gate) = self.held.lock().unwrap().take() {
            gate.notify_one();
        }
    }

    /// Credentialed view-session pairings asked of the owning Mac.
    pub(crate) fn pairings(&self) -> usize {
        self.pairings.load(Ordering::SeqCst)
    }

    /// Credential-free descriptor re-checks.
    pub(crate) fn preflights(&self) -> usize {
        self.preflights.load(Ordering::SeqCst)
    }

    fn current(&self) -> PeerAnswer {
        *self.answer.lock().unwrap()
    }

    fn thread_url(&self) -> String {
        format!("{FIXTURE_ORIGIN}/{FIXTURE_ENVIRONMENT}/{FIXTURE_THREAD}")
    }

    /// A real (development-file) endpoint on the owning Mac's origin.
    fn endpoint(&self, run_id: &str, with_thread: bool) -> Arc<dyn ChatEndpoint> {
        let threads: BTreeMap<_, _> = with_thread
            .then(|| (run_id.to_owned(), FIXTURE_THREAD.to_owned()))
            .into_iter()
            .collect();
        let path = self.endpoint_dir.path().join("endpoint.json");
        let file = serde_json::json!({
            "origin": FIXTURE_ORIGIN,
            "environmentId": FIXTURE_ENVIRONMENT,
            "threads": threads,
            "bearerTokenFile": self.endpoint_dir.path().join("bearer"),
            "pairingCommand": ["/usr/bin/false"],
        });
        std::fs::write(&path, file.to_string()).unwrap();
        Arc::new(DevEndpoint::from_file(&path).expect("fixture endpoint"))
    }
}

#[async_trait]
impl LinkedChatPeer for FakeOwningMac {
    async fn chat_endpoint(
        &self,
        environment_id: &str,
        run_id: String,
        thread_id: String,
    ) -> Result<Arc<dyn ChatEndpoint>, LinkedPeerError> {
        assert_eq!(
            (environment_id, thread_id.as_str()),
            (FIXTURE_ENVIRONMENT, FIXTURE_THREAD)
        );
        self.pairings.fetch_add(1, Ordering::SeqCst);
        let gate = self.held.lock().unwrap().clone();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        match self.current() {
            PeerAnswer::OtherProtocol => Err(LinkedPeerError::IncompatibleProtocol),
            PeerAnswer::Compatible => Ok(self.endpoint(&run_id, true)),
            PeerAnswer::PairsWithoutThread => Ok(self.endpoint(&run_id, false)),
            PeerAnswer::PairingFails(error) | PeerAnswer::Refuses(error) => Err(error),
        }
    }

    async fn chat_url(
        &self,
        _environment_id: &str,
        _thread_id: &str,
    ) -> Result<String, LinkedPeerError> {
        match self.current() {
            PeerAnswer::Refuses(error) => Err(error),
            _ => Ok(self.thread_url()),
        }
    }

    async fn chat_preflight(
        &self,
        _environment_id: &str,
        _thread_id: &str,
    ) -> Result<RemoteChatViewPreflight, LinkedPeerError> {
        self.preflights.fetch_add(1, Ordering::SeqCst);
        let thread_url = self.thread_url();
        match self.current() {
            PeerAnswer::OtherProtocol => {
                Ok(RemoteChatViewPreflight::VersionMismatch { thread_url })
            }
            PeerAnswer::Refuses(error) => Err(error),
            _ => Ok(RemoteChatViewPreflight::Compatible {
                origin: FIXTURE_ORIGIN.to_owned(),
                thread_url,
            }),
        }
    }
}

/// The linked route every Board run of the mock app resolves to.
pub(crate) struct LinkedRouteFixture {
    pub(crate) peer: Arc<FakeOwningMac>,
    /// False: the route cannot be used (departed, no pair, no sign-in).
    routable: AtomicBool,
}

impl LinkedRouteFixture {
    pub(crate) fn new(answer: PeerAnswer) -> Self {
        Self {
            peer: Arc::new(FakeOwningMac {
                answer: Mutex::new(answer),
                endpoint_dir: tempfile::tempdir().unwrap(),
                pairings: AtomicUsize::new(0),
                preflights: AtomicUsize::new(0),
                held: Mutex::new(None),
            }),
            routable: AtomicBool::new(true),
        }
    }

    pub(crate) fn set_routable(&self, routable: bool) {
        self.routable.store(routable, Ordering::SeqCst);
    }

    pub(super) fn linked_route(&self) -> Result<LinkedRoute, RouteFailure> {
        if !self.routable.load(Ordering::SeqCst) {
            return Err(RouteFailure::Unreachable);
        }
        Ok(LinkedRoute {
            host: self.peer.clone(),
            source_environment_id: "local".to_owned(),
            local_mac_id: "this-mac".to_owned(),
            route: BoardChatRoute {
                owner_mac_id: "the-mini".to_owned(),
                environment_id: FIXTURE_ENVIRONMENT.to_owned(),
                thread_id: FIXTURE_THREAD.to_owned(),
            },
        })
    }
}
