//! Destination-local compare-and-set of T3 thread workspace metadata.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    read_thread,
    receipt::{write_durable, EDIT},
    valid_project_id, AttachedHost, BoardThreadLanding, BoardThreadTransfer, ChatEndpoint,
    RpcConnection, RpcError,
};
use crate::{
    command_journal::digest,
    host_config::chat_host_dir,
    private_file::read_if_present,
    remote_chat_view::{valid_environment_id, valid_thread_id},
};

pub struct BoardThreadRebind<'a> {
    pub command_id: Uuid,
    pub transfer: &'a BoardThreadTransfer,
    pub project_id: &'a str,
    /// The exact raw branch and checkout reported by T3 after transfer.
    pub expected: &'a BoardThreadLanding,
    /// The canonical Ticketry checkout already verified by the Worktree owner.
    pub tracked: &'a BoardThreadLanding,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardThreadRebindOutcome {
    Applied,
    Pending,
    Refused,
}

impl AttachedHost {
    /// Rebind the same landed thread to this Mac's verified Ticketry checkout.
    /// Retain the former worktree. Replays verify the current projection.
    pub async fn board_thread_rebind(
        &self,
        data_directory: &Path,
        request: &BoardThreadRebind<'_>,
    ) -> Result<BoardThreadRebindOutcome, String> {
        let ledger = Ledger::new(data_directory, request)?;
        let unavailable = "The destination My T3 Code connection could not be verified.";
        let Ok((rpc, endpoint)) = self.open_peer_rpc().await else {
            return offline(&ledger, unavailable);
        };
        if endpoint.environment_id() != request.transfer.destination_environment_id
            || endpoint.loopback_http_port().is_none()
        {
            return offline(&ledger, unavailable);
        }
        execute(&rpc, request, &ledger).await
    }
}

fn offline(ledger: &Ledger, reason: &str) -> Result<BoardThreadRebindOutcome, String> {
    if ledger.read()?.is_some() {
        Ok(BoardThreadRebindOutcome::Pending)
    } else {
        Err(reason.into())
    }
}

async fn execute(
    rpc: &RpcConnection,
    request: &BoardThreadRebind<'_>,
    ledger: &Ledger,
) -> Result<BoardThreadRebindOutcome, String> {
    use BoardThreadRebindOutcome::{Applied, Pending, Refused};

    let previous = ledger.read()?;
    let initial = landing(rpc, request).await;
    match initial {
        Some(ref current) if same_landing(current, request.tracked) => return Ok(Applied),
        Some(ref current) if same_landing(current, request.expected) => {}
        Some(_) if previous.is_none() => return Ok(Refused),
        _ => return Ok(Pending),
    }
    if let Some(saved) = previous {
        if saved.refused {
            return Ok(Refused);
        }
    } else {
        ledger.claim()?;
    }

    // T3 reserves commandId and commits its receipt and effects together.
    // While the preimage is exact we can replay only the saved payload.
    let answer = rpc
        .call("orchestration.dispatchCommand", ledger.payload.clone())
        .await;
    let observed = landing(rpc, request).await;
    if observed
        .as_ref()
        .is_some_and(|current| same_landing(current, request.tracked))
    {
        return Ok(Applied);
    }
    if matches!(answer, Err(RpcError::Rejected { .. }))
        && observed
            .as_ref()
            .is_some_and(|current| same_landing(current, request.expected))
        && ledger.refuse().is_ok()
    {
        return Ok(Refused);
    }
    Ok(Pending)
}

fn same_landing(left: &BoardThreadLanding, right: &BoardThreadLanding) -> bool {
    left.branch == right.branch && left.worktree_path.as_os_str() == right.worktree_path.as_os_str()
}

async fn landing(
    rpc: &RpcConnection,
    request: &BoardThreadRebind<'_>,
) -> Option<BoardThreadLanding> {
    read_thread(rpc, &request.transfer.destination_thread_id)
        .await
        .ok()?
        .landing(request.project_id)
        .ok()
}

#[derive(Deserialize, Serialize)]
struct Record {
    payload: Value,
    project_id: String,
    handoff_id: String,
    refused: bool,
}

struct Ledger {
    path: PathBuf,
    payload: Value,
    project_id: String,
    handoff_id: String,
}

impl Ledger {
    fn new(data_directory: &Path, request: &BoardThreadRebind<'_>) -> Result<Self, String> {
        let BoardThreadRebind {
            command_id,
            transfer,
            project_id,
            expected,
            tracked,
        } = request;
        let invalid = "The destination chat worktree rebind is invalid.";
        let source_path = expected.worktree_path.to_str().ok_or(invalid)?;
        let tracked_path = tracked.worktree_path.to_str().ok_or(invalid)?;
        let tracked_branch = tracked
            .branch
            .as_deref()
            .filter(|branch| !branch.trim().is_empty())
            .ok_or(invalid)?;
        if command_id.is_nil()
            || !valid_environment_id(&transfer.destination_environment_id)
            || !valid_thread_id(&transfer.destination_thread_id)
            || transfer.handoff_id.trim().is_empty()
            || !valid_project_id(project_id)
            || !expected.worktree_path.is_absolute()
            || !tracked.worktree_path.is_absolute()
        {
            return Err(invalid.into());
        }
        let name = digest(&[
            &transfer.destination_environment_id,
            &transfer.destination_thread_id,
        ]);
        let path = chat_host_dir(data_directory)
            .join("board-thread-rebinds")
            .join(format!("{name}.json"));
        let payload = json!({
            "type": "thread.metadata.update",
            "commandId": command_id.to_string(),
            "threadId": transfer.destination_thread_id,
            "expectedBranch": expected.branch,
            "expectedWorktreePath": source_path,
            "branch": tracked_branch,
            "worktreePath": tracked_path,
        });
        Ok(Self {
            path,
            payload,
            project_id: (*project_id).to_owned(),
            handoff_id: transfer.handoff_id.clone(),
        })
    }

    fn read(&self) -> Result<Option<Record>, String> {
        let unreadable = "Ticketry couldn’t read the destination chat worktree rebind receipt.";
        let Some(bytes) = read_if_present(&self.path).map_err(|_| unreadable)? else {
            return Ok(None);
        };
        let record: Record = serde_json::from_slice(&bytes).map_err(|_| unreadable)?;
        if record.payload != self.payload
            || record.project_id != self.project_id
            || record.handoff_id != self.handoff_id
        {
            return Err("This worktree rebind no longer matches its saved request.".into());
        }
        Ok(Some(record))
    }

    fn claim(&self) -> Result<(), String> {
        let _edit = EDIT
            .lock()
            .map_err(|_| "The destination worktree rebind receipt is unavailable.")?;
        if self.read()?.is_some() {
            return Ok(());
        }
        write_durable(&self.path, &self.record(false))
    }

    fn refuse(&self) -> Result<(), String> {
        let _edit = EDIT
            .lock()
            .map_err(|_| "The destination worktree rebind receipt is unavailable.")?;
        if self.read()?.is_none() {
            return Err("The destination worktree rebind receipt is missing.".into());
        }
        write_durable(&self.path, &self.record(true))
    }

    fn record(&self, refused: bool) -> Record {
        Record {
            payload: self.payload.clone(),
            project_id: self.project_id.clone(),
            handoff_id: self.handoff_id.clone(),
            refused,
        }
    }
}

#[cfg(test)]
#[path = "rebind_tests.rs"]
mod tests;
