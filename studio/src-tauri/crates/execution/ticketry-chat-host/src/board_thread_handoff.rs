//! One source T3 move. After the first send, only authoritative projections
//! can resolve uncertainty. T3 allocates the handoff ID itself.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    remote_chat_view::{valid_environment_id, valid_thread_id},
    rpc_connection::{RpcConnection, RpcError},
    AttachedHost, ChatEndpoint,
};

mod local;
mod rebind;
mod receipt;
mod tools;
pub use rebind::{BoardThreadRebind, BoardThreadRebindOutcome};
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BoardThreadHandoff {
    #[serde(
        serialize_with = "serialize_operation_id",
        deserialize_with = "deserialize_operation_id"
    )]
    pub operation_id: Uuid,
    pub source_environment_id: String,
    pub source_thread_id: String,
    pub destination_environment_id: String,
    pub destination_project_id: String,
}

fn serialize_operation_id<S: serde::Serializer>(
    id: &Uuid,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(id)
}

fn deserialize_operation_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Uuid, D::Error> {
    String::deserialize(deserializer)?
        .parse()
        .map_err(serde::de::Error::custom)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct BoardThreadTransfer {
    pub handoff_id: String,
    pub destination_environment_id: String,
    pub destination_thread_id: String,
}

/// Verified on the receiving Mac. Its path stays on that Mac.
#[derive(Debug, Eq, PartialEq)]
pub struct BoardThreadLanding {
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum BoardThreadHandoffOutcome {
    Departed(BoardThreadTransfer),
    Pending,
    Refused,
}

impl AttachedHost {
    /// Starts an admitted T3 handoff after the caller has fenced the source
    /// ticket and verified the destination Board pair, Module and code receipt.
    /// A departed receipt authorizes destination verification, not publication.
    /// The caller keeps its fence after an ambiguous error or Pending.
    pub async fn board_thread_handoff(
        &self,
        data_directory: &Path,
        intent: &BoardThreadHandoff,
    ) -> Result<BoardThreadHandoffOutcome, String> {
        let unavailable = "The source My T3 Code connection could not be verified.";
        validate_intent(intent)?;
        let saved = receipt::Ledger::new(data_directory, intent).lookup(intent)?;
        if let Some(ref saved) = saved {
            if saved.outcome != BoardThreadHandoffOutcome::Pending {
                return Ok(saved.outcome.clone());
            }
        }
        let Ok((rpc, endpoint)) = self.open_peer_rpc().await else {
            return saved
                .map(|_| BoardThreadHandoffOutcome::Pending)
                .ok_or_else(|| unavailable.into());
        };
        if endpoint.environment_id() != intent.source_environment_id
            || endpoint.loopback_http_port().is_none()
        {
            return saved
                .map(|_| BoardThreadHandoffOutcome::Pending)
                .ok_or_else(|| unavailable.into());
        }
        execute(data_directory, intent, &rpc).await
    }

    /// Read the landed thread on this Mac. The caller must verify the
    /// checkout's Git identity against the code receipt before adoption.
    pub async fn board_thread_landing(
        &self,
        transfer: &BoardThreadTransfer,
        project_id: &str,
    ) -> Result<BoardThreadLanding, String> {
        let unavailable = "The destination My T3 Code connection could not be verified.";
        if !valid_environment_id(&transfer.destination_environment_id)
            || !valid_thread_id(&transfer.destination_thread_id)
            || !valid_project_id(project_id)
        {
            return Err("The destination chat move identity is invalid.".into());
        }
        let (rpc, endpoint) = self.open_peer_rpc().await.map_err(|_| unavailable)?;
        if endpoint.environment_id() != transfer.destination_environment_id
            || endpoint.loopback_http_port().is_none()
        {
            return Err(unavailable.into());
        }
        let landed = read_thread(&rpc, &transfer.destination_thread_id)
            .await
            .map_err(|_| "The destination chat could not be read.")?;
        landed.landing(project_id)
    }
}

impl ProjectedThread {
    fn landing(self, project_id: &str) -> Result<BoardThreadLanding, String> {
        if self.project_id.as_deref() != Some(project_id) {
            return Err("The destination chat belongs to a different T3 Code project.".into());
        }
        let worktree_path = self
            .worktree_path
            .filter(|path| path.is_absolute())
            .ok_or("T3 Code did not report a destination worktree.")?;
        Ok(BoardThreadLanding {
            worktree_path,
            branch: self.branch,
        })
    }
}

fn valid_project_id(project_id: &str) -> bool {
    project_id.trim() == project_id
        && !project_id.is_empty()
        && project_id.len() <= 4096
        && !project_id.chars().any(char::is_control)
}

fn validate_intent(intent: &BoardThreadHandoff) -> Result<(), String> {
    if intent.operation_id.is_nil()
        || !valid_environment_id(&intent.source_environment_id)
        || !valid_environment_id(&intent.destination_environment_id)
        || intent.source_environment_id == intent.destination_environment_id
        || !valid_thread_id(&intent.source_thread_id)
        || !valid_project_id(&intent.destination_project_id)
    {
        return Err("The Board chat move identity is invalid.".into());
    }
    Ok(())
}

async fn execute(
    data_directory: &Path,
    intent: &BoardThreadHandoff,
    rpc: &RpcConnection,
) -> Result<BoardThreadHandoffOutcome, String> {
    let ledger = receipt::Ledger::new(data_directory, intent);
    let existing = ledger.lookup(intent)?;
    if let Some(ref saved) = existing {
        if saved.outcome != BoardThreadHandoffOutcome::Pending {
            return Ok(saved.outcome.clone());
        }
    }
    let observed = projection(rpc, intent).await;
    if let Some(saved) = existing {
        return Ok(ledger
            .reconcile(intent, saved, observed.ok(), false)
            .unwrap_or(BoardThreadHandoffOutcome::Pending));
    }
    let observed = observed.map_err(|_| "The source chat could not be checked before moving.")?;
    let baseline = match borrowed_state(&observed) {
        None => None,
        Some(("failed", id)) => Some(id.to_owned()),
        _ => return Err("The source chat already has a T3 move.".into()),
    };
    let saved = match ledger.claim(intent, baseline)? {
        receipt::Claim::Send(saved) => saved,
        receipt::Claim::Existing(saved) => return Ok(saved.outcome),
    };
    // The request intentionally has no Ticketry operation ID on the wire.
    // The journal and T3's own projection prevent a second Start.
    let answer = rpc
        .call(
            "threadHandoff.start",
            json!({
                "threadId": intent.source_thread_id,
                "environmentId": intent.destination_environment_id,
                "projectId": intent.destination_project_id,
            }),
        )
        .await;
    if let Ok(value) = &answer {
        if let Ok(handoff) = serde_json::from_value::<Handoff>(value.clone()) {
            if let Some(outcome) = saved.observes(intent, &handoff) {
                return Ok(ledger
                    .save_observation(intent, Some(&handoff.handoff_id), outcome)
                    .map_or(BoardThreadHandoffOutcome::Pending, |saved| saved.outcome));
            }
        }
    }
    let rejected = matches!(answer, Err(RpcError::Rejected { .. }));
    Ok(ledger
        .reconcile(intent, saved, projection(rpc, intent).await.ok(), rejected)
        .unwrap_or(BoardThreadHandoffOutcome::Pending))
}

#[derive(Deserialize)]
struct Projection {
    thread: ProjectedThread,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectedThread {
    id: String,
    handoff: Option<Handoff>,
    project_id: Option<String>,
    archived_at: Option<String>,
    deleted_at: Option<String>,
    worktree_path: Option<PathBuf>,
    branch: Option<String>,
    tool_overrides: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Handoff {
    state: String,
    handoff_id: String,
    environment_id: String,
    project_id: Option<String>,
    thread_id: Option<String>,
}

fn borrowed_state(observed: &Option<Handoff>) -> Option<(&str, &str)> {
    observed
        .as_ref()
        .map(|handoff| (handoff.state.as_str(), handoff.handoff_id.as_str()))
}

async fn projection(
    rpc: &RpcConnection,
    intent: &BoardThreadHandoff,
) -> Result<Option<Handoff>, RpcError> {
    Ok(read_thread(rpc, &intent.source_thread_id).await?.handoff)
}

async fn read_thread(rpc: &RpcConnection, thread_id: &str) -> Result<ProjectedThread, RpcError> {
    let value = rpc
        .call(
            "orchestration.getThreadProjection",
            json!({ "threadId": thread_id }),
        )
        .await?;
    let projection: Projection = serde_json::from_value(value).map_err(|_| RpcError::Defect)?;
    if projection.thread.id != thread_id {
        return Err(RpcError::Defect);
    }
    Ok(projection.thread)
}
