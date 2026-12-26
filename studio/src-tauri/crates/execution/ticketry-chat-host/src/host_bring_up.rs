//! One attempt to bring the sidecar to Ready: adopt or spawn (an installed
//! `t3` is re-hashed first), wait for the environment descriptor, check the
//! pin, issue the orchestration session and apply the host settings patch.
//!
//! Adoption, the wait for a spawned child and every health poll use the one
//! identity predicate, [`identify`]; the spawned child must be the pid its
//! runtime record names. A sidecar this attempt spawned is stopped on every
//! error after the spawn. Until Ready the child stays in the supervisor's
//! [`SpawnSlot`], so a Retry that cancels the attempt stops it too. Every
//! session is issued through the supervisor's [`SessionLedger`], so a
//! cancelled attempt leaves nothing unrevoked.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::process::Child;

use crate::auth_session::{Scopes, SessionLedger};
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_config::ChatHostConfig;
use crate::host_status::ChatHostStatusReason;
use crate::installed_runtime_check::verify_executable_before_spawn;
use crate::pin::EnvironmentDescriptor;
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::rest_state::RestState;
use crate::runtime_record::{assess, identify, AdoptDecision};
use crate::settings_patch::apply_host_settings;
use crate::sidecar_process::{spawn_serve, stop_owned};

/// T3's exit status when another server holds the home's ownership lock.
const HOME_LOCKED_EXIT: i32 = 78;

/// A sidecar at Ready.
pub(crate) struct RunningHost {
    /// Present only for a sidecar this supervisor spawned.
    pub(crate) child: Option<Child>,
    pub(crate) pid: u32,
    pub(crate) endpoint: Arc<SupervisedEndpoint>,
    pub(crate) issued_at: Instant,
    /// Health polls that found this sidecar answering as itself.
    pub(crate) healthy_polls: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BringUpError {
    VersionMismatch {
        found: String,
        expected: String,
    },
    /// Needs a person (or a Retry); not retried under backoff.
    Failed(ChatHostStatusReason),
    /// Worth another attempt under backoff. Once the attempts run out the
    /// host is `Failed` with this reason.
    Transient(ChatHostStatusReason),
}

impl BringUpError {
    const RETRY: Self = Self::Transient(ChatHostStatusReason::GaveUp);
}

/// The child an attempt spawned, held outside the attempt's future until
/// Ready. The sidecar outlives a dropped `Child` (`kill_on_drop(false)`, so a
/// Ticketry quit leaves it to be adopted); a Retry that cancels the attempt
/// takes it from here and stops it instead.
#[derive(Debug, Default)]
pub(crate) struct SpawnSlot(Mutex<Option<Child>>);

impl SpawnSlot {
    fn park(&self, child: Child) {
        *self.0.lock().unwrap() = Some(child);
    }

    pub(crate) fn take(&self) -> Option<Child> {
        self.0.lock().unwrap().take()
    }

    fn exited(&self) -> Option<std::process::ExitStatus> {
        self.0.lock().unwrap().as_mut()?.try_wait().ok().flatten()
    }

    /// Stops the parked child, if any.
    pub(crate) async fn stop(&self) {
        if let Some(mut child) = self.take() {
            stop_owned(&mut child).await;
        }
    }
}

pub(crate) async fn bring_up(
    config: &ChatHostConfig,
    ledger: &SessionLedger,
    spawned: &SpawnSlot,
    rest: RestState,
) -> Result<RunningHost, BringUpError> {
    let (pid, descriptor) = match assess(config).await {
        AdoptDecision::Adopt { pid, descriptor } => (pid, descriptor),
        AdoptDecision::VersionMismatch { found, expected } => {
            return Err(BringUpError::VersionMismatch { found, expected })
        }
        AdoptDecision::Spawn(_) => spawn_and_wait(config, spawned).await?,
    };
    match sign_in(config, ledger, descriptor).await {
        Ok(endpoint) => Ok(RunningHost {
            child: spawned.take(),
            pid,
            endpoint: Arc::new(endpoint.following(rest)),
            issued_at: Instant::now(),
            healthy_polls: 0,
        }),
        Err(error) => {
            spawned.stop().await;
            Err(error)
        }
    }
}

/// Issues the orchestration session and applies the settings patch. A patch
/// that fails keeps the host out of Ready: T3 could otherwise continue
/// threads after an update on its own.
async fn sign_in(
    config: &ChatHostConfig,
    ledger: &SessionLedger,
    descriptor: EnvironmentDescriptor,
) -> Result<SupervisedEndpoint, BringUpError> {
    let session = ledger
        .issue(config, Scopes::ORCHESTRATION)
        .await
        .map_err(|_| BringUpError::Failed(ChatHostStatusReason::SignInRefused))?;
    if let Err(error) = apply_settings(config, ledger).await {
        eprintln!("[chat-host] could not apply the host settings patch: {error}");
        ledger.revoke(config, &session.session_id).await;
        return Err(BringUpError::Transient(
            ChatHostStatusReason::SettingsRefused,
        ));
    }
    Ok(SupervisedEndpoint::new(
        config.clone(),
        descriptor.environment_id,
        session.session_id.clone(),
        session.token.clone(),
    ))
}

/// The sidecar's pid and descriptor; a child this attempt owns is in the slot.
type Started = (u32, EnvironmentDescriptor);

pub(crate) async fn spawn_and_wait(
    config: &ChatHostConfig,
    spawned: &SpawnSlot,
) -> Result<Started, BringUpError> {
    check_installed_executable(config).await?;
    let child = spawn_serve(config).map_err(|error| {
        eprintln!("[chat-host] {error}");
        BringUpError::Failed(ChatHostStatusReason::SpawnFailed)
    })?;
    let pid = child.id().unwrap_or_default();
    spawned.park(child);
    let deadline = Instant::now() + config.timing.ready_timeout;
    let poll = poll_interval(config);
    loop {
        if let Some(status) = spawned.exited() {
            // Exited and reaped: nothing is left to stop.
            spawned.take();
            if status.code() == Some(HOME_LOCKED_EXIT) {
                return await_lock_holder(config, deadline).await;
            }
            if config.managed_policy_path.exists() {
                return Err(BringUpError::Failed(ChatHostStatusReason::ManagedPolicy));
            }
            return Err(BringUpError::RETRY);
        }
        match identify(config, Some(pid)).await {
            AdoptDecision::Adopt { descriptor, .. } => return Ok((pid, descriptor)),
            AdoptDecision::VersionMismatch { found, expected } => {
                spawned.stop().await;
                return Err(BringUpError::VersionMismatch { found, expected });
            }
            AdoptDecision::Spawn(_) => {}
        }
        if Instant::now() >= deadline {
            spawned.stop().await;
            return Err(BringUpError::RETRY);
        }
        tokio::time::sleep(poll).await;
    }
}

/// An installed `t3` is re-hashed before every spawn (D-38); the override is
/// not. A changed one is never run.
async fn check_installed_executable(config: &ChatHostConfig) -> Result<(), BringUpError> {
    let Some(sha256) = config.expected_executable_sha256().map(str::to_owned) else {
        return Ok(());
    };
    let executable = config.executable().to_path_buf();
    let checked =
        tokio::task::spawn_blocking(move || verify_executable_before_spawn(&executable, &sha256)).await;
    match checked {
        Ok(Ok(())) => Ok(()),
        _ => {
            eprintln!("[chat-host] the installed t3 changed after it was checked; not run");
            Err(BringUpError::Failed(ChatHostStatusReason::ExecutableChanged))
        }
    }
}

/// After exit 78 another server holds the home. It may still be starting, so
/// it is asked again until the ready deadline before the home counts as in use.
async fn await_lock_holder(
    config: &ChatHostConfig,
    deadline: Instant,
) -> Result<Started, BringUpError> {
    let poll = poll_interval(config);
    loop {
        match assess(config).await {
            AdoptDecision::Adopt { pid, descriptor } => return Ok((pid, descriptor)),
            AdoptDecision::VersionMismatch { found, expected } => {
                return Err(BringUpError::VersionMismatch { found, expected })
            }
            AdoptDecision::Spawn(_) if Instant::now() >= deadline => {
                return Err(BringUpError::Failed(ChatHostStatusReason::HomeInUse))
            }
            AdoptDecision::Spawn(_) => tokio::time::sleep(poll).await,
        }
    }
}

fn poll_interval(config: &ChatHostConfig) -> Duration {
    config.timing.health_interval.min(Duration::from_millis(50))
}

/// `continueThreadsAfterServerUpdate: false`, sent with a 10-minute settings
/// session that is revoked straight after, on success and failure alike. A
/// cancelled attempt leaves it in the ledger, which the supervisor revokes.
async fn apply_settings(config: &ChatHostConfig, ledger: &SessionLedger) -> Result<(), String> {
    let session = ledger
        .issue(config, Scopes::PROVIDERS_MANAGE)
        .await
        .map_err(|error| error.to_string())?;
    let result: Result<(), RpcError> = async {
        let connection = RpcConnection::open(&config.origin(), &session.token).await?;
        apply_host_settings(&connection).await
    }
    .await;
    ledger.revoke(config, &session.session_id).await;
    result.map_err(|error| error.to_string())
}
