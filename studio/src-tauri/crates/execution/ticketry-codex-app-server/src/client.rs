use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{broadcast, Mutex};

use crate::connection::Connection;
use crate::{CodexAppServerError, CodexThreadTitles};

const RESTART_POLL_INTERVAL: Duration = Duration::from_millis(100);
const HEALTH_POLL_INTERVAL: Duration = Duration::from_secs(1);
/// How long the child is kept without a request. A start takes under a second.
const UNUSED_LIMIT: Duration = Duration::from_secs(60);
const MAX_RESTART_ATTEMPTS: u32 = 5;
const MAX_RESTART_DELAY: Duration = Duration::from_millis(1_600);

#[derive(Clone)]
pub struct CodexAppServerClient {
    resident: Arc<Mutex<Resident>>,
    restarts: broadcast::Sender<()>,
}

impl CodexAppServerClient {
    pub async fn start(executable: impl AsRef<Path>) -> Result<Self, CodexAppServerError> {
        Self::start_with(executable.as_ref(), UNUSED_LIMIT).await
    }

    async fn start_with(
        executable: &Path,
        unused_limit: Duration,
    ) -> Result<Self, CodexAppServerError> {
        let restarts = broadcast::channel(1).0;
        let mut resident = Resident::new(executable.to_path_buf(), restarts.clone(), unused_limit);
        resident.connect().await?;
        let resident = Arc::new(Mutex::new(resident));
        tokio::spawn(supervise(Arc::downgrade(&resident)));
        Ok(Self { resident, restarts })
    }

    pub fn subscribe_restarts(&self) -> broadcast::Receiver<()> {
        self.restarts.subscribe()
    }
}

#[async_trait]
impl CodexThreadTitles for CodexAppServerClient {
    async fn read_thread_title(
        &self,
        thread_id: &str,
    ) -> Result<Option<String>, CodexAppServerError> {
        let mut resident = self.resident.lock().await;
        let result = resident
            .request(
                "thread/read",
                json!({"threadId": thread_id, "includeTurns": false}),
            )
            .await?;
        let response: ThreadReadResponse = serde_json::from_value(result).map_err(|error| {
            let error = CodexAppServerError::protocol(error.to_string());
            resident.log_current_failure(&error);
            error
        })?;
        Ok(response
            .thread
            .name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty()))
    }

    async fn set_thread_title(
        &self,
        thread_id: &str,
        name: &str,
    ) -> Result<(), CodexAppServerError> {
        self.resident
            .lock()
            .await
            .request(
                "thread/name/set",
                json!({"threadId": thread_id, "name": name}),
            )
            .await
            .map(|_| ())
    }
}

struct Resident {
    executable: PathBuf,
    connection: Option<Connection>,
    next_request_id: u64,
    restarts: broadcast::Sender<()>,
    restart_attempts: u32,
    restart_after: Instant,
    unavailable: bool,
    notify_when_verified: bool,
    recovery_probe_pending: bool,
    unused_limit: Duration,
    last_used: Instant,
    /// The child was stopped for want of use: the next request starts it.
    resting: bool,
}

impl Resident {
    fn new(executable: PathBuf, restarts: broadcast::Sender<()>, unused_limit: Duration) -> Self {
        Self {
            executable,
            connection: None,
            next_request_id: 1,
            restarts,
            restart_attempts: 0,
            restart_after: Instant::now(),
            unavailable: false,
            notify_when_verified: false,
            recovery_probe_pending: false,
            unused_limit,
            last_used: Instant::now(),
            resting: false,
        }
    }

    async fn connect(&mut self) -> Result<(), CodexAppServerError> {
        let mut connection = Connection::spawn(&self.executable).await?;
        let request_id = self.take_request_id();
        connection
            .request(
                request_id,
                "initialize",
                json!({
                    "clientInfo": {
                        "name": "ticketry",
                        "title": "Ticketry",
                        "version": env!("CARGO_PKG_VERSION"),
                    }
                }),
            )
            .await?;
        self.connection = Some(connection);
        Ok(())
    }

    /// Starting a resting child again is not a restart: nobody is told, and
    /// only a failure to start counts toward giving up.
    async fn wake_or_recover(&mut self) -> Result<(), CodexAppServerError> {
        if !std::mem::take(&mut self.resting) {
            return self.recover().await;
        }
        let woken = self.connect().await;
        if woken.is_err() {
            self.record_connection_loss();
        }
        woken
    }

    /// Stops a healthy child nobody has asked anything for `unused_limit`.
    fn rest_if_unused(&mut self) {
        if self.last_used.elapsed() >= self.unused_limit
            && !self.recovery_probe_pending
            && self.connection.take().is_some()
        {
            self.resting = true;
        }
    }

    async fn recover(&mut self) -> Result<(), CodexAppServerError> {
        if self.unavailable || self.restart_attempts >= MAX_RESTART_ATTEMPTS {
            self.unavailable = true;
            return Err(CodexAppServerError::unavailable(
                "codex app-server title reader unavailable after repeated restarts",
            ));
        }
        if Instant::now() < self.restart_after {
            return Err(CodexAppServerError::unavailable(
                "codex app-server title reader unavailable while restart is backing off",
            ));
        }

        self.restart_attempts += 1;
        let result = self.connect().await;
        self.recovery_probe_pending = result.is_ok();
        self.restart_after = Instant::now() + restart_delay(self.restart_attempts);
        if result.is_err() && self.restart_attempts >= MAX_RESTART_ATTEMPTS {
            self.unavailable = true;
        }
        result
    }

    async fn request(
        &mut self,
        method: &'static str,
        params: Value,
    ) -> Result<Value, CodexAppServerError> {
        self.last_used = Instant::now();
        if self.connection.is_none() {
            self.wake_or_recover().await?;
        }
        let request_id = self.take_request_id();
        let result = self
            .connection
            .as_mut()
            .expect("connect installs a resident connection")
            .request(request_id, method, params)
            .await;
        if let Err(error) = &result {
            self.log_current_failure(error);
        }
        match result {
            Err(error) if error.is_transport() => {
                self.notify_when_verified = true;
                self.record_connection_loss();
                Err(error)
            }
            result => {
                self.record_served_request();
                result
            }
        }
    }

    fn take_request_id(&mut self) -> u64 {
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        request_id
    }

    fn log_current_failure(&mut self, error: &CodexAppServerError) {
        if let Some(connection) = self.connection.as_mut() {
            connection.log_failure(error);
        }
    }

    fn record_connection_loss(&mut self) {
        self.notify_when_verified |= self
            .connection
            .take()
            .is_some_and(|connection| connection.served_request);
        self.recovery_probe_pending = false;
        if self.restart_attempts == 0 {
            self.restart_after = Instant::now() + RESTART_POLL_INTERVAL;
        }
    }

    fn record_served_request(&mut self) {
        if let Some(connection) = self.connection.as_mut() {
            connection.served_request = true;
        }
        self.restart_attempts = 0;
        self.restart_after = Instant::now();
        if std::mem::take(&mut self.notify_when_verified) {
            let _ = self.restarts.send(());
        }
    }

    async fn restart_if_exited(&mut self) -> bool {
        if self.unavailable {
            return false;
        }
        if self.resting {
            return true;
        }
        if let Some(connection) = self.connection.as_mut() {
            if !connection.has_exited().unwrap_or(true) {
                self.recovery_probe_pending = false;
                if self.notify_when_verified {
                    self.notify_when_verified = false;
                    let _ = self.restarts.send(());
                }
                self.rest_if_unused();
                return true;
            }
            self.record_connection_loss();
        }
        let _ = self.recover().await;
        !self.unavailable
    }

    fn next_poll_delay(&self) -> Option<Duration> {
        if self.unavailable {
            return None;
        }
        if self.resting {
            return Some(HEALTH_POLL_INTERVAL);
        }
        match self.connection.as_ref() {
            Some(_) if self.recovery_probe_pending => Some(RESTART_POLL_INTERVAL),
            Some(_) => Some(HEALTH_POLL_INTERVAL),
            None => Some(self.restart_after.saturating_duration_since(Instant::now())),
        }
    }
}

async fn supervise(resident: Weak<Mutex<Resident>>) {
    loop {
        let Some(resident) = resident.upgrade() else {
            return;
        };
        let delay = {
            let mut resident = resident.lock().await;
            if !resident.restart_if_exited().await {
                return;
            }
            resident.next_poll_delay()
        };
        let Some(delay) = delay else {
            return;
        };
        tokio::time::sleep(delay).await;
    }
}

fn restart_delay(attempt: u32) -> Duration {
    RESTART_POLL_INTERVAL
        .saturating_mul(1 << attempt.saturating_sub(1))
        .min(MAX_RESTART_DELAY)
}

#[derive(Deserialize)]
struct ThreadReadResponse {
    thread: ThreadSummary,
}

#[derive(Deserialize)]
struct ThreadSummary {
    name: Option<String>,
}

#[cfg(all(test, unix))]
#[path = "client_rest_tests.rs"]
mod rest_tests;
