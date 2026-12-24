//! The user's own T3 Code server as a chat host (plan S5, D-85): the
//! supervisor's counterpart for a server Ticketry does not own. It publishes
//! a status and, while Ready, an endpoint. It never spawns, stops, holds,
//! installs or restarts anything (plan D11) and never changes a server-wide
//! setting (plan D12).
//!
//! One task polls every `poll_interval`: it re-reads the saved record (so a
//! new link takes effect without a restart), reads the descriptor at the
//! record's origin with no credential, and only when the descriptor's
//! environment is the record's does it send the root sign-in, at most once
//! per `auth_interval` or on [`AttachedHost::check_now`] (plan D20, D-86).

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sea_orm::DatabaseConnection;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::attached_auth_http::{DescriptorRead, SessionRead, read_descriptor, read_session};
use crate::attached_search::find_moved_server;
use crate::attached_server_record::{
    AttachedConnection, AttachedServerRecord, RecordError, read_environment_record, read_record,
    write_record_if_unchanged,
};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::host_health::HostSignals;
use crate::host_status::{ChatHostStatus, ChatHostStatusReason};
use crate::pin::T3_PIN;
use crate::run_server_names::{RunServerNames, install_tag};
use crate::secret::BearerToken;

/// How often the attached host looks. Tests scale these down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AttachedTiming {
    pub(crate) poll_interval: Duration,
    pub(crate) auth_interval: Duration,
}

impl Default for AttachedTiming {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(2),
            auth_interval: Duration::from_secs(60),
        }
    }
}

/// What the attached host is built from.
#[derive(Clone, Debug)]
pub struct AttachedHostConfig {
    pub data_dir: PathBuf,
    pub run_store: Option<DatabaseConnection>,
    /// Ports the search for a moved server may look on (plan D19, S9). No
    /// default: the desktop passes it, and an empty range (`1..=0`) turns
    /// the search off.
    pub search_range: RangeInclusive<u16>,
    pub(crate) timing: AttachedTiming,
}

impl AttachedHostConfig {
    pub fn new(
        data_dir: PathBuf,
        run_store: Option<DatabaseConnection>,
        search_range: RangeInclusive<u16>,
    ) -> Self {
        Self {
            data_dir,
            run_store,
            search_range,
            timing: AttachedTiming::default(),
        }
    }
}

enum AttachedControl {
    CheckNow,
    Shutdown,
}

/// The handle to the attached host.
pub struct AttachedHost {
    data_dir: PathBuf,
    environment_id: Option<String>,
    run_store: Option<DatabaseConnection>,
    t3_code_ports: RangeInclusive<u16>,
    names: RunServerNames,
    signals: Arc<HostSignals>,
    /// The bearer a connection reported expired; cleared when the record's
    /// bearer changes.
    expired: Arc<Mutex<Option<BearerToken>>>,
    control: mpsc::UnboundedSender<AttachedControl>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for AttachedHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AttachedHost")
            .field("status", &self.signals.status())
            .finish_non_exhaustive()
    }
}

impl AttachedHost {
    /// Starts polling. Must be called inside a Tokio runtime.
    pub fn start(config: AttachedHostConfig) -> Arc<Self> {
        let identity = read_record(&config.data_dir)
            .ok()
            .flatten()
            .map(|record| record.connection.environment_id);
        Self::start_scoped(config, identity)
    }

    /// Starts an independent poller for the named saved environment.
    pub fn start_for(config: AttachedHostConfig, environment_id: String) -> Arc<Self> {
        Self::start_scoped(config, Some(environment_id))
    }

    fn start_scoped(config: AttachedHostConfig, environment_id: Option<String>) -> Arc<Self> {
        let signals = Arc::new(HostSignals::new(ChatHostStatus::Starting));
        let expired = Arc::new(Mutex::new(None));
        let (control, commands) = mpsc::unbounded_channel();
        let names = RunServerNames::attached_for(&config.data_dir);
        let tag = install_tag(&config.data_dir);
        let data_dir = config.data_dir.clone();
        let run_store = config.run_store.clone();
        let t3_code_ports = config.search_range.clone();
        let task = tokio::spawn(poll_loop(
            config,
            environment_id.clone(),
            tag,
            signals.clone(),
            expired.clone(),
            commands,
        ));
        Arc::new(Self {
            data_dir,
            environment_id,
            run_store,
            t3_code_ports,
            names,
            signals,
            expired,
            control,
            task: Mutex::new(Some(task)),
        })
    }

    pub fn status(&self) -> ChatHostStatus {
        self.signals.status()
    }

    pub fn subscribe_status(&self) -> watch::Receiver<ChatHostStatus> {
        self.signals.subscribe()
    }

    /// Where the user's own T3 Code listens; a Preview is never on these.
    pub(crate) fn t3_code_ports(&self) -> &RangeInclusive<u16> {
        &self.t3_code_ports
    }

    /// The endpoint while Ready.
    pub fn endpoint(&self) -> Option<Arc<SupervisedEndpoint>> {
        self.signals.endpoint()
    }

    /// The Ready endpoint still has the same saved sign-in and origin.
    pub(crate) fn endpoint_is_attached(&self, endpoint: &Arc<SupervisedEndpoint>) -> bool {
        let Ok(Some(record)) = attached_record(&self.data_dir, self.environment_id.as_deref())
        else {
            return false;
        };
        record.connection.origin == endpoint.origin()
            && record.connection.environment_id == endpoint.environment_id()
            && same(&record.bearer, &endpoint.bearer_token())
            && self.endpoint().is_some_and(|current| Arc::ptr_eq(&current, endpoint))
    }

    pub(crate) fn ready_epoch(&self) -> u64 {
        self.signals.ready_epoch()
    }

    pub(crate) fn run_server_names(&self) -> RunServerNames {
        self.names.clone()
    }

    pub(crate) fn run_store(&self) -> Option<&DatabaseConnection> {
        self.run_store.as_ref()
    }

    /// What may be shown about the saved connection.
    pub fn connection(&self) -> Option<AttachedConnection> {
        attached_record(&self.data_dir, self.environment_id.as_deref())
            .ok()
            .flatten()
            .map(|record| record.connection)
    }

    /// One poll now, with the authenticated read (Check again).
    pub fn check_now(&self) {
        let _ = self.control.send(AttachedControl::CheckNow);
    }

    /// A launch, watch, cleanup or settings connection was refused with
    /// `refused`: while that is the saved sign-in, `Failed(SignInExpired)`
    /// until a new link replaces it. A refusal of an earlier sign-in, one a
    /// new link already replaced, changes nothing.
    pub(crate) fn report_auth_expired(&self, refused: &BearerToken) {
        *self.expired.lock().unwrap() = Some(refused.clone());
        self.check_now();
    }

    /// Stops polling. Nothing on the server is touched.
    pub async fn shutdown(&self) {
        let _ = self.control.send(AttachedControl::Shutdown);
        let task = self.task.lock().unwrap().take();
        if let Some(mut task) = task {
            if tokio::time::timeout(Duration::from_secs(2), &mut task)
                .await
                .is_err()
            {
                task.abort();
            }
        }
    }
}

fn same(one: &BearerToken, other: &BearerToken) -> bool {
    one.expose_for_header() == other.expose_for_header()
}

/// The last authenticated read: for which bearer, when, and its answer.
struct AuthCheck {
    bearer: BearerToken,
    at: Instant,
    authenticated: bool,
}

async fn poll_loop(
    config: AttachedHostConfig,
    environment_id: Option<String>,
    tag: String,
    signals: Arc<HostSignals>,
    expired: Arc<Mutex<Option<BearerToken>>>,
    mut commands: mpsc::UnboundedReceiver<AttachedControl>,
) {
    let mut last_auth: Option<AuthCheck> = None;
    let mut forced = true;
    loop {
        poll_once(
            &config,
            &tag,
            &signals,
            &expired,
            &mut last_auth,
            forced,
            environment_id.as_deref(),
        )
        .await;
        forced = false;
        tokio::select! {
            command = commands.recv() => match command {
                Some(AttachedControl::CheckNow) => forced = true,
                Some(AttachedControl::Shutdown) | None => {
                    signals.not_ready(ChatHostStatus::Off);
                    return;
                }
            },
            () = tokio::time::sleep(config.timing.poll_interval) => {}
        }
    }
}

async fn poll_once(
    config: &AttachedHostConfig,
    tag: &str,
    signals: &HostSignals,
    expired: &Mutex<Option<BearerToken>>,
    last_auth: &mut Option<AuthCheck>,
    forced: bool,
    environment_id: Option<&str>,
) {
    let record = match attached_record(&config.data_dir, environment_id) {
        Ok(Some(record)) => record,
        Ok(None) | Err(_) => {
            *last_auth = None;
            return signals.not_ready(ChatHostStatus::Off);
        }
    };
    let origin = record.connection.origin.clone();
    let descriptor = match read_descriptor(&origin).await {
        DescriptorRead::Answered(descriptor) => descriptor,
        DescriptorRead::NotAnswering | DescriptorRead::NotT3 => {
            if adopt_moved_server(config, &record, last_auth, expired).await {
                return signals.not_ready(ChatHostStatus::Starting);
            }
            return signals.not_ready(ChatHostStatus::Unreachable);
        }
    };
    if descriptor.environment_id != record.connection.environment_id {
        // Plan D20: nothing bearing a credential goes to this origin.
        *last_auth = None;
        signals.not_ready(ChatHostStatus::Unreachable);
        if adopt_moved_server(config, &record, last_auth, expired).await {
            return signals.not_ready(ChatHostStatus::Starting);
        }
        return signals.not_ready(ChatHostStatus::Failed(ChatHostStatusReason::ServerChanged));
    }
    if descriptor.orchestration_protocol_version != T3_PIN.protocol {
        return signals.not_ready(ChatHostStatus::VersionMismatch {
            found: descriptor.orchestration_protocol_version.to_string(),
            expected: T3_PIN.protocol.to_string(),
        });
    }
    {
        let mut reported = expired.lock().unwrap();
        match reported.as_ref() {
            Some(bearer) if same(bearer, &record.bearer) => {
                drop(reported);
                return signals
                    .not_ready(ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired));
            }
            Some(_) => *reported = None,
            None => {}
        }
    }
    let due = forced
        || last_auth.as_ref().is_none_or(|check| {
            !same(&check.bearer, &record.bearer)
                || check.at.elapsed() >= config.timing.auth_interval
        });
    if due {
        let authenticated = match read_session(&origin, &record.bearer).await {
            SessionRead::Authenticated => true,
            SessionRead::NotAuthenticated => false,
            SessionRead::Unreachable => {
                return signals.not_ready(ChatHostStatus::Unreachable);
            }
        };
        *last_auth = Some(AuthCheck {
            bearer: record.bearer.clone(),
            at: Instant::now(),
            authenticated,
        });
    }
    if !last_auth.as_ref().is_some_and(|check| check.authenticated) {
        return signals.not_ready(ChatHostStatus::Failed(ChatHostStatusReason::SignInExpired));
    }
    publish(config, tag, signals, record);
}

fn attached_record(
    data_dir: &std::path::Path,
    environment_id: Option<&str>,
) -> Result<Option<AttachedServerRecord>, RecordError> {
    match environment_id {
        Some(id) => read_environment_record(data_dir, id),
        None => read_record(data_dir),
    }
}

/// Plan S9: looks for the record's server on the search range and, when it
/// is found, saves its origin with the same sign-in (no new link). The next
/// poll signs in there afresh and publishes it, so the desktop rebuilds its
/// chat views on the new origin. An expiry reported meanwhile came from
/// whatever answered on the old port, so it is dropped: the found server's
/// own sign-in check decides.
async fn adopt_moved_server(
    config: &AttachedHostConfig,
    record: &AttachedServerRecord,
    last_auth: &mut Option<AuthCheck>,
    expired: &Mutex<Option<BearerToken>>,
) -> bool {
    let Some(origin) = find_moved_server(
        &record.connection.origin,
        &record.connection.environment_id,
        &config.search_range,
    )
    .await
    else {
        return false;
    };
    // A Disconnect or a new link while the search ran wins: the write
    // happens only over the record this poll read, under the record lock.
    let mut moved = record.clone();
    moved.connection.origin = origin;
    if !matches!(
        write_record_if_unchanged(&config.data_dir, record, &moved),
        Ok(true)
    ) {
        return false;
    }
    *last_auth = None;
    *expired.lock().unwrap() = None;
    true
}

/// Publishes the record's endpoint, keeping the current one when nothing
/// that a connection uses has changed. A new origin is first a poll of
/// `Starting` with no endpoint, so the desktop sees the host leave Ready
/// and rebuilds its chat views on the new origin (plan S5, D-91).
fn publish(
    config: &AttachedHostConfig,
    tag: &str,
    signals: &HostSignals,
    record: AttachedServerRecord,
) {
    if let Some(current) = signals.endpoint() {
        if current.origin() != record.connection.origin {
            return signals.not_ready(ChatHostStatus::Starting);
        }
        if current.environment_id() == record.connection.environment_id
            && same(&current.bearer_token(), &record.bearer)
        {
            return signals.ready(current);
        }
    }
    signals.ready(Arc::new(SupervisedEndpoint::attached(
        record.connection.origin,
        record.connection.environment_id,
        record.bearer,
        config.run_store.clone(),
        tag,
    )));
}

#[cfg(test)]
#[path = "attached_host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "attached_launch_tests.rs"]
mod launch_tests;

#[cfg(test)]
#[path = "attached_search_tests.rs"]
mod search_tests;
