//! A ticket Chat parent delegates one subtask to a T3 child thread
//! (CDN-4087): check the parent, reserve the subtask, send
//! `delegated_task.request`, verify the child, bind its run.
//!
//! The parent is the calling run's own row: a live, unclosed, task-scoped
//! chat run on this chat server whose thread exists. Its thread must have
//! exactly one running turn; the child inherits that thread's model and
//! modes. Every id is written before the first send, so a lost reply is
//! resolved by sending the same command again (T3 answers a repeat with the
//! same reply) and by reading the projections, never by a new delegation.
//! A child that is not verified in time is reported pending and keeps the
//! subtask reserved; the caller asks again with the same request id.

use std::time::Duration;

use sea_orm::EntityTrait;
use ticketry_entities::agent_run;
use ticketry_launch::{
    DelegationRefusal, DelegationReport, DelegationRequest, DelegationState, RunHost,
};
use ticketry_runs::{work_item_id_forms, RunHostKind};

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::digest;
use crate::delegation_bind::{bind_child, BindParent};
use crate::delegation_commands::{delegation_task_text, DelegatedTask};
use crate::delegation_journal::{
    advance, by_request, record_sequence, reserve, DelegationRow, JournalState, Reservation,
};
use crate::delegation_projection::{parent_standing, ParentRefusal, VerifiedChild};
use crate::delegation_verify::{verify_delegation, Verification};
use crate::launch_participant::mint_id;
use crate::launch_service::ChatRunHost;
use crate::model_selection::provider_instance;
use crate::orchestration_commands::DISPATCH_COMMAND;
use crate::rpc_connection::RpcError;
use crate::thread_projection::{read_projection_value, RawProjection};

/// How long one call waits for T3 to show the child before answering
/// pending.
#[cfg(not(test))]
pub(crate) const VERIFY_BUDGET: Duration = Duration::from_secs(10);
#[cfg(test)]
pub(crate) const VERIFY_BUDGET: Duration = Duration::from_millis(600);

fn refuse(code: &'static str, message: impl Into<String>) -> DelegationRefusal {
    DelegationRefusal::new(code, message)
}

fn storage(error: impl std::fmt::Display) -> DelegationRefusal {
    refuse("storage_failed", error.to_string())
}

/// The calling run as a delegating parent.
struct ParentRun {
    thread_id: String,
    bind: BindParent,
}

impl ChatRunHost {
    pub(crate) async fn delegate_subtask(
        &self,
        request: DelegationRequest,
    ) -> Result<DelegationReport, DelegationRefusal> {
        let endpoint = self
            .ready_endpoint()
            .ok()
            .filter(|_| RunHost::accepts_ticket_launches(self))
            .ok_or_else(|| refuse("chat_host_unavailable", "The chat host is not ready."))?;
        let parent = self.delegating_parent(&request, &endpoint).await?;
        let input_digest = digest(&[
            &request.target_issue_id,
            &request.brief,
            request.model.as_deref().unwrap_or(""),
        ]);
        if let Some(row) = by_request(
            &self.database,
            &request.parent_agent_run_id,
            &request.client_request_id,
        )
        .await
        .map_err(storage)?
        {
            return self.resume(row, &input_digest, &parent, &endpoint).await;
        }
        let projection = match read_projection_value(
            endpoint.origin(),
            &endpoint.bearer_token(),
            &parent.thread_id,
        )
        .await
        {
            RawProjection::Present(projection) => projection,
            RawProjection::Missing => {
                return Err(refuse("parent_thread_missing", "The parent thread is gone."))
            }
            RawProjection::Unreachable => {
                return Err(refuse("chat_host_unavailable", "The parent thread is unreadable."))
            }
        };
        let standing = parent_standing(&projection, &parent.thread_id).map_err(parent_refusal)?;
        let instance = standing.model_selection["instanceId"].as_str().unwrap_or("");
        if provider_instance(&request.policy_provider).map(|p| p.as_str()) != Some(instance) {
            return Err(refuse(
                "provider_not_permitted",
                format!(
                    "Launch policy runs the subtask on {}, but the parent thread runs on {instance}.",
                    request.policy_provider
                ),
            ));
        }
        let parent_model = standing.model_selection["model"].as_str().unwrap_or("");
        if let Some(model) = request.model.as_deref().filter(|model| *model != parent_model) {
            return Err(refuse(
                "model_not_permitted",
                format!("A delegated child runs on the parent's model {parent_model}, not {model}."),
            ));
        }
        let task = DelegatedTask {
            command_id: mint_id("ticketry-delegate"),
            parent_thread_id: parent.thread_id.clone(),
            parent_run_id: standing.run_id.clone(),
            parent_node_id: standing.root_node_id.clone(),
            task: delegation_task_text(&request.parent_key, &request.target_key, &request.brief),
            model_selection: standing.model_selection.clone(),
            runtime_mode: standing.runtime_mode.clone(),
            interaction_mode: standing.interaction_mode.clone(),
        };
        let mut bind = parent.bind.clone();
        bind.model = Some(parent_model.to_owned());
        bind.brief = task.task.clone();
        let parent = ParentRun { bind, ..parent };
        let row = DelegationRow {
            command_id: task.command_id.clone(),
            parent_agent_run_id: request.parent_agent_run_id.clone(),
            client_request_id: request.client_request_id.clone(),
            input_digest: input_digest.clone(),
            target_issue_id: simple_id(&request.target_issue_id),
            child_agent_run_id: uuid::Uuid::new_v4().simple().to_string(),
            child_effect_id: uuid::Uuid::new_v4().simple().to_string(),
            environment_id: endpoint.environment_id().to_owned(),
            parent_thread_id: parent.thread_id.clone(),
            parent_t3_run_id: standing.run_id,
            parent_node_id: standing.root_node_id,
            payload: task.command().payload,
            state: JournalState::Reserved,
            delegated_task_id: None,
            child_thread_id: None,
            error: None,
        };
        match reserve(&self.database, &row).await.map_err(storage)? {
            Reservation::Reserved(row) => self.carry(row, &parent, &endpoint).await,
            Reservation::Existing(row) => {
                self.resume(row, &input_digest, &parent, &endpoint).await
            }
            Reservation::TargetBusy => Err(refuse(
                "subtask_busy",
                "The subtask already has a live run or a delegation in progress.",
            )),
        }
    }

    /// The calling run, checked as a delegating ticket Chat parent.
    async fn delegating_parent(
        &self,
        request: &DelegationRequest,
        endpoint: &SupervisedEndpoint,
    ) -> Result<ParentRun, DelegationRefusal> {
        let run = agent_run::Entity::find_by_id(&request.parent_agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str())
            .ok_or_else(|| refuse("parent_not_chat", "Only a ticket Chat run can delegate."))?;
        if run.scope != "task" {
            return Err(refuse("parent_not_ticket_chat", "Only a ticket Chat run can delegate."));
        }
        if run.ended_at.is_some() || run.closed_at.is_some() {
            return Err(refuse("parent_inactive", "The calling run has ended."));
        }
        if !work_item_id_forms(&request.parent_issue_id).contains(&run.issue_id) {
            return Err(refuse("parent_mismatch", "The calling run is on another work item."));
        }
        if run.t3_environment_id.as_deref() != Some(endpoint.environment_id()) {
            return Err(refuse("parent_on_other_host", "The calling run is on another chat server."));
        }
        let thread_id = run
            .t3_thread_id
            .ok_or_else(|| refuse("parent_not_started", "The calling run has no thread yet."))?;
        Ok(ParentRun {
            thread_id,
            bind: BindParent {
                issue_id: run.issue_id,
                project_id: simple_id(&request.project_id),
                provider: run.agent,
                cwd: run.cwd,
                model: run.launch_model,
                brief: String::new(),
            },
        })
    }

    /// Carries on an earlier row of the same request.
    async fn resume(
        &self,
        row: DelegationRow,
        input_digest: &str,
        parent: &ParentRun,
        endpoint: &SupervisedEndpoint,
    ) -> Result<DelegationReport, DelegationRefusal> {
        if row.input_digest != input_digest {
            return Err(refuse(
                "client_request_conflict",
                "This client request id already delegated something else.",
            ));
        }
        let mut bind = parent.bind.clone();
        bind.model = row.payload["modelSelection"]["model"].as_str().map(str::to_owned);
        bind.brief = row.payload["task"].as_str().unwrap_or_default().to_owned();
        let parent = ParentRun {
            thread_id: parent.thread_id.clone(),
            bind,
        };
        self.carry(row, &parent, endpoint).await
    }

    /// Sends a reserved row, then verifies and binds its child.
    async fn carry(
        &self,
        row: DelegationRow,
        parent: &ParentRun,
        endpoint: &SupervisedEndpoint,
    ) -> Result<DelegationReport, DelegationRefusal> {
        match row.state {
            JournalState::Bound => return Ok(report(&row, DelegationState::Launched)),
            JournalState::Rejected => {
                return Err(refuse("delegation_refused", row.error.unwrap_or_default()))
            }
            JournalState::Failed => {
                return Err(refuse("delegation_failed", row.error.unwrap_or_default()))
            }
            JournalState::Reserved => self.send(&row, endpoint).await?,
            JournalState::Dispatched => {}
        }
        let task = DelegatedTask::from_payload(&row.payload)
            .ok_or_else(|| storage("the journaled delegation is unreadable"))?;
        match verify_delegation(endpoint, &task, VERIFY_BUDGET).await {
            Verification::Verified(child) => self.bind(row, &child, parent).await,
            Verification::Pending(task_id) => {
                let mut pending = report(&row, DelegationState::Pending);
                pending.delegated_task_id = task_id;
                Ok(pending)
            }
            Verification::Contradicted(why) => {
                self.fail(&row, &why).await?;
                Err(refuse("delegation_unverified", why))
            }
        }
    }

    /// Sends the journaled command. A refusal ends the delegation; a lost
    /// reply leaves it reserved for the projections to settle.
    async fn send(
        &self,
        row: &DelegationRow,
        endpoint: &SupervisedEndpoint,
    ) -> Result<(), DelegationRefusal> {
        let Ok(connection) = self.access.open_connection(endpoint).await else {
            return Ok(());
        };
        match connection.call(DISPATCH_COMMAND, row.payload.clone()).await {
            Ok(reply) => {
                advance(&self.database, &row.command_id, JournalState::Dispatched, None, None, None)
                    .await
                    .map_err(storage)?;
                record_sequence(&self.database, &row.command_id, reply["sequence"].as_i64())
                    .await
                    .map_err(storage)
            }
            Err(RpcError::Rejected { message, .. }) => self.rejected(row, &message).await,
            Err(RpcError::Defect) => self.rejected(row, &RpcError::Defect.to_string()).await,
            Err(_) => Ok(()),
        }
    }

    async fn rejected(&self, row: &DelegationRow, message: &str) -> Result<(), DelegationRefusal> {
        advance(&self.database, &row.command_id, JournalState::Rejected, None, None, Some(message))
            .await
            .map_err(storage)?;
        Err(refuse("delegation_refused", message))
    }

    async fn fail(&self, row: &DelegationRow, why: &str) -> Result<(), DelegationRefusal> {
        advance(&self.database, &row.command_id, JournalState::Failed, None, None, Some(why))
            .await
            .map_err(storage)
            .map(drop)
    }

    async fn bind(
        &self,
        row: DelegationRow,
        child: &VerifiedChild,
        parent: &ParentRun,
    ) -> Result<DelegationReport, DelegationRefusal> {
        match bind_child(&self.runs, &row, child, &parent.bind).await {
            Ok(_) => {
                let mut bound = report(&row, DelegationState::Launched);
                bound.delegated_task_id = Some(child.task_id.clone());
                bound.child_thread_id = Some(child.child_thread_id.clone());
                Ok(bound)
            }
            Err(error) => {
                let why = error.to_string();
                self.fail(&row, &why).await?;
                Err(refuse("delegation_unbound", why))
            }
        }
    }
}

fn parent_refusal(refusal: ParentRefusal) -> DelegationRefusal {
    match refusal {
        ParentRefusal::NotRunning => refuse(
            "parent_not_running",
            "The parent thread has no running turn to delegate from.",
        ),
        ParentRefusal::Ambiguous => refuse(
            "parent_ambiguous",
            "The parent thread has more than one running turn.",
        ),
        ParentRefusal::ProviderUnsupported(provider) => refuse(
            "provider_not_permitted",
            format!("A delegated child cannot run on {provider}."),
        ),
        ParentRefusal::Unreadable(what) => refuse(
            "parent_thread_unreadable",
            format!("The parent thread lacks {what}."),
        ),
    }
}

fn simple_id(id: &str) -> String {
    work_item_id_forms(id)[1].clone()
}

fn report(row: &DelegationRow, state: DelegationState) -> DelegationReport {
    DelegationReport {
        state,
        agent_run_id: row.child_agent_run_id.clone(),
        command_id: row.command_id.clone(),
        environment_id: row.environment_id.clone(),
        delegated_task_id: row.delegated_task_id.clone(),
        child_thread_id: row.child_thread_id.clone(),
    }
}

#[cfg(test)]
#[path = "delegation_service_tests.rs"]
mod tests;
