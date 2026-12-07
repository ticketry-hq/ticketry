//! One attempt to bring the sidecar to Ready: adopt or spawn, wait for the
//! environment descriptor, check the pin, issue the orchestration session and
//! apply the host settings patch.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::process::Child;

use crate::auth_session::{issue_session, revoke_session, Scopes};
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_config::ChatHostConfig;
use crate::host_status::ChatHostStatusReason;
use crate::pin::{fetch_environment, EnvironmentDescriptor, T3_PIN};
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::runtime_record::{assess, read_runtime_record, AdoptDecision};
use crate::settings_patch::apply_host_settings;
use crate::sidecar_process::{pid_alive, spawn_serve, stop_owned};

/// T3's exit status when another server holds the home's ownership lock.
const HOME_LOCKED_EXIT: i32 = 78;

/// A sidecar at Ready.
pub(crate) struct RunningHost {
    /// Present only for a sidecar this supervisor spawned.
    pub(crate) child: Option<Child>,
    pub(crate) pid: u32,
    pub(crate) endpoint: Arc<SupervisedEndpoint>,
    pub(crate) issued_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BringUpError {
    VersionMismatch {
        found: String,
        expected: String,
    },
    /// Needs a person (or a Retry); not retried under backoff.
    Failed(ChatHostStatusReason),
    /// Worth another attempt under backoff.
    Transient,
}

pub(crate) async fn bring_up(config: &ChatHostConfig) -> Result<RunningHost, BringUpError> {
    let (child, pid, descriptor) = match assess(config).await {
        AdoptDecision::Adopt { pid, descriptor } => (None, pid, descriptor),
        AdoptDecision::VersionMismatch { found, expected } => {
            return Err(BringUpError::VersionMismatch { found, expected })
        }
        AdoptDecision::Spawn(_) => spawn_and_wait(config).await?,
    };
    let session = issue_session(config, Scopes::ORCHESTRATION)
        .await
        .map_err(|_| BringUpError::Failed(ChatHostStatusReason::SignInRefused))?;
    if let Err(error) = apply_settings(config).await {
        // The patch is retried on the next bring-up; the host is still usable.
        eprintln!("[chat-host] could not apply the host settings patch: {error}");
    }
    let endpoint = SupervisedEndpoint::new(
        config.clone(),
        descriptor.environment_id,
        session.session_id.clone(),
        session.token.clone(),
    );
    Ok(RunningHost {
        child,
        pid,
        endpoint: Arc::new(endpoint),
        issued_at: Instant::now(),
    })
}

type Started = (Option<Child>, u32, EnvironmentDescriptor);

async fn spawn_and_wait(config: &ChatHostConfig) -> Result<Started, BringUpError> {
    let mut child = spawn_serve(config).map_err(|error| {
        eprintln!("[chat-host] {error}");
        BringUpError::Failed(ChatHostStatusReason::SpawnFailed)
    })?;
    let pid = child.id().unwrap_or_default();
    let deadline = Instant::now() + config.timing.ready_timeout;
    let poll = config.timing.health_interval.min(Duration::from_millis(50));
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            if status.code() == Some(HOME_LOCKED_EXIT) {
                return match assess(config).await {
                    AdoptDecision::Adopt { pid, descriptor } => Ok((None, pid, descriptor)),
                    AdoptDecision::VersionMismatch { found, expected } => {
                        Err(BringUpError::VersionMismatch { found, expected })
                    }
                    AdoptDecision::Spawn(_) => {
                        Err(BringUpError::Failed(ChatHostStatusReason::HomeInUse))
                    }
                };
            }
            if config.managed_policy_path.exists() {
                return Err(BringUpError::Failed(ChatHostStatusReason::ManagedPolicy));
            }
            return Err(BringUpError::Transient);
        }
        if let Some(descriptor) = answering_record(config).await {
            if let Err(mismatch) = T3_PIN.check(&descriptor) {
                stop_owned(&mut child).await;
                return Err(BringUpError::VersionMismatch {
                    found: mismatch.found,
                    expected: mismatch.expected,
                });
            }
            return Ok((Some(child), pid, descriptor));
        }
        if Instant::now() >= deadline {
            stop_owned(&mut child).await;
            return Err(BringUpError::Transient);
        }
        tokio::time::sleep(poll).await;
    }
}

/// The descriptor, once a live server has recorded this profile's port.
async fn answering_record(config: &ChatHostConfig) -> Option<EnvironmentDescriptor> {
    let record = read_runtime_record(&config.runtime_record_path())?;
    if record.port != config.port() || !pid_alive(record.pid) {
        return None;
    }
    fetch_environment(&config.origin(), config.timing.descriptor_timeout).await
}

/// `continueThreadsAfterServerUpdate: false`, sent with a short-lived
/// settings session that is revoked straight after.
async fn apply_settings(config: &ChatHostConfig) -> Result<(), String> {
    let session = issue_session(config, Scopes::PROVIDERS_MANAGE)
        .await
        .map_err(|error| error.to_string())?;
    let result: Result<(), RpcError> = async {
        let connection = RpcConnection::open(&config.origin(), &session.token).await?;
        apply_host_settings(&connection).await
    }
    .await;
    revoke_session(config, &session.session_id).await;
    result.map_err(|error| error.to_string())
}
