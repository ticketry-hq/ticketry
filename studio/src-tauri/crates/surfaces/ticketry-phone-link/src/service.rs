//! The link's life: off until turned on, one listener while it is on, and a
//! shutdown that never waits for an open stream.

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use chrono::Utc;
use serde::Serialize;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{
    paired_devices::PairedDevices,
    pairing_code::PairingCodes,
    routes::{self, LinkShared, LinkState},
    PairedPhone, PairingCode, PhoneLinkConfig, PhoneLinkHost,
};

/// How long stopping waits for calls already being answered. Streams end at
/// once; only a slow GraphQL call or start could still be running.
const LAST_CALLS: Duration = Duration::from_secs(3);

/// What Settings shows.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneLinkStatus {
    pub enabled: bool,
    pub listening: bool,
    /// The origin a phone types; the link answers under `/phone-link` there.
    pub address: String,
    /// Why an enabled link is not listening, in plain words.
    pub problem: Option<String>,
    pub devices: Vec<PairedPhone>,
}

struct Listener {
    address: SocketAddr,
    closing: CancellationToken,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct Listening {
    listener: Option<Listener>,
    problem: Option<String>,
}

/// One phone link owned by one Ticketry process.
pub struct PhoneLinkService {
    shared: Arc<LinkShared>,
    /// Turning on, turning off and quitting take turns.
    turn: tokio::sync::Mutex<()>,
    listening: Mutex<Listening>,
}

impl PhoneLinkService {
    /// Opens the link when its file says it is on. It never fails: what went
    /// wrong is in [`PhoneLinkStatus::problem`].
    pub async fn start(config: PhoneLinkConfig, host: PhoneLinkHost) -> Self {
        let (devices, problem) = PairedDevices::open(&config.data_directory);
        let codes = PairingCodes::new(config.fixed_code.as_deref());
        let service = Self {
            shared: Arc::new(LinkShared {
                config,
                host,
                devices,
                codes,
            }),
            turn: tokio::sync::Mutex::new(()),
            listening: Mutex::new(Listening {
                listener: None,
                problem,
            }),
        };
        if service.shared.devices.enabled() {
            let _turn = service.turn.lock().await;
            service.open().await;
        }
        service
    }

    pub fn status(&self) -> PhoneLinkStatus {
        let listening = self.listening();
        PhoneLinkStatus {
            enabled: self.shared.devices.enabled(),
            listening: listening.listener.is_some(),
            address: self.address(&listening),
            problem: listening.problem.clone(),
            devices: self.shared.devices.list(),
        }
    }

    /// Turns the link on or off now, and for the next launch. Turning on a
    /// link that could not listen tries again.
    pub async fn set_enabled(&self, enabled: bool) -> Result<PhoneLinkStatus, String> {
        let _turn = self.turn.lock().await;
        self.shared.devices.set_enabled(enabled)?;
        if enabled {
            self.open().await;
        } else {
            self.close().await;
            self.listening().problem = None;
        }
        Ok(self.status())
    }

    /// Mints the code for one phone, replacing any that still waits.
    pub fn create_code(&self) -> Result<PairingCode, String> {
        let listening = self.listening();
        if listening.listener.is_none() {
            return Err("Turn on the phone link first.".to_owned());
        }
        let address = self.address(&listening);
        Ok(self.shared.codes.create(address, Utc::now()))
    }

    /// Takes a phone's sign-in away and ends its open streams.
    pub fn remove_device(&self, device_id: &str) -> Result<PhoneLinkStatus, String> {
        self.shared.devices.remove(device_id)?;
        Ok(self.status())
    }

    /// Stops listening and waits for it. The link stays on for next launch.
    pub async fn shutdown(&self) {
        let _turn = self.turn.lock().await;
        self.close().await;
    }

    async fn open(&self) {
        if self.listening().listener.is_some() {
            return;
        }
        let port = self.shared.config.port;
        let bound = match tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
            Ok(listener) => listener.local_addr().map(|address| (listener, address)),
            Err(error) => Err(error),
        };
        let mut listening = self.listening();
        let (listener, address) = match bound {
            Ok(bound) => bound,
            Err(error) => {
                listening.problem = Some(format!(
                    "The phone link could not use port {port} on this Mac: {error}"
                ));
                return;
            }
        };
        let closing = CancellationToken::new();
        let app = routes::router(LinkState {
            shared: self.shared.clone(),
            closing: closing.clone(),
        });
        let stopped = closing.clone().cancelled_owned();
        let task = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, app)
                .with_graceful_shutdown(stopped)
                .await
            {
                eprintln!("Ticketry's phone link stopped: {error}");
            }
        });
        listening.problem = None;
        listening.listener = Some(Listener {
            address,
            closing,
            task,
        });
    }

    async fn close(&self) {
        self.shared.codes.drop_waiting();
        let listener = self.listening().listener.take();
        let Some(Listener {
            closing, mut task, ..
        }) = listener
        else {
            return;
        };
        closing.cancel();
        if tokio::time::timeout(LAST_CALLS, &mut task).await.is_err() {
            task.abort();
        }
    }

    fn address(&self, listening: &Listening) -> String {
        let port = listening
            .listener
            .as_ref()
            .map_or(self.shared.config.port, |listener| listener.address.port());
        format!("http://{}:{port}", Ipv4Addr::LOCALHOST)
    }

    fn listening(&self) -> MutexGuard<'_, Listening> {
        self.listening
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for PhoneLinkService {
    /// A link nobody shut down still lets go of its port and streams.
    fn drop(&mut self) {
        if let Some(listener) = self.listening().listener.take() {
            listener.closing.cancel();
        }
    }
}
