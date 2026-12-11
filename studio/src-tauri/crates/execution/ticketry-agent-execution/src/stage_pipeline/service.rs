use super::{
    agent::{StagePipelineAgent, TerminalPipelineAgent},
    clock::{StagePipelineClock, SystemClock},
    records,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};
use ticketry_entities::{launch_effect, stage_pipeline_run as run, worktree};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    LaunchPolicyDecision, StagePipelineDefinition, StagePipelineStepKind,
};
use ticketry_workspace_runtime::{
    RepositoryLocks, RunWorktreeIntegrationService, WorktreeStatusService,
};

/// One durable stage pipeline. Module turns serialize only Merge attempts;
/// independent run locks let checks in other modules keep making progress.
#[derive(Clone)]
pub struct StagePipelineService {
    pub(crate) database: DatabaseConnection,
    pub(crate) agent: Arc<dyn StagePipelineAgent>,
    pub(crate) integration: RunWorktreeIntegrationService,
    pub(crate) clock: Arc<dyn StagePipelineClock>,
}

#[derive(Clone, Copy, PartialEq)]
enum PipelineStart<'a> {
    Direct,
    PolicyLaunch { request_id: &'a str },
    Adopt,
}

impl StagePipelineService {
    pub fn production(
        database: DatabaseConnection,
        launch: TerminalLaunchService,
        cleanup: TerminalCleanupService,
    ) -> Self {
        Self::with_agent(
            database.clone(),
            Arc::new(TerminalPipelineAgent {
                database,
                launch,
                cleanup,
            }),
        )
    }

    pub fn with_agent(database: DatabaseConnection, agent: Arc<dyn StagePipelineAgent>) -> Self {
        Self::with_agent_and_clock(database, agent, Arc::new(SystemClock))
    }

    pub fn with_agent_and_clock(
        database: DatabaseConnection,
        agent: Arc<dyn StagePipelineAgent>,
        clock: Arc<dyn StagePipelineClock>,
    ) -> Self {
        let status = WorktreeStatusService::with_locks(database.clone(), RepositoryLocks::shared());
        Self {
            database,
            agent,
            integration: RunWorktreeIntegrationService::new(status),
            clock,
        }
    }

    pub async fn start(
        &self,
        decision: &LaunchPolicyDecision,
        checkout_path: String,
        existing_agent_run_id: Option<String>,
    ) -> Result<run::Model, String> {
        self.create(
            decision,
            checkout_path,
            existing_agent_run_id,
            PipelineStart::Direct,
        )
        .await?
        .ok_or_else(|| "pipeline launch was not admitted".to_owned())
    }

    /// A normal launch can add a chat alongside the existing workflow. It
    /// only owns the state pipeline if there is no Workflow run or unfinished
    /// pipeline to preserve.
    pub(crate) async fn start_for_launch(
        &self,
        decision: &LaunchPolicyDecision,
        checkout_path: String,
        request_id: &str,
    ) -> Result<Option<run::Model>, String> {
        self.create(
            decision,
            checkout_path,
            None,
            PipelineStart::PolicyLaunch { request_id },
        )
        .await
    }

    /// Campaign launch already delivered `first_prompt`; adopt that Agent step
    /// without typing it again into the live session.
    pub(crate) async fn adopt_launch(
        &self,
        decision: &LaunchPolicyDecision,
        checkout_path: String,
        agent_run_id: String,
    ) -> Result<run::Model, String> {
        self.create(
            decision,
            checkout_path,
            Some(agent_run_id),
            PipelineStart::Adopt,
        )
        .await?
        .ok_or_else(|| "pipeline launch was not adopted".to_owned())
    }

    async fn create(
        &self,
        decision: &LaunchPolicyDecision,
        checkout_path: String,
        agent_run_id: Option<String>,
        start: PipelineStart<'_>,
    ) -> Result<Option<run::Model>, String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Err("edition_feature_unavailable".into());
        }
        let _guard = lock(&format!("issue:{}", records::compact(&decision.task_id))).await;
        if let Some(existing) = run::Entity::find()
            .filter(run::Column::DecisionId.eq(&decision.decision_id))
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
        {
            return Ok(Some(existing));
        }
        let task_id = records::compact(&decision.task_id);
        let person_request = match start {
            PipelineStart::PolicyLaunch { request_id }
                if decision.caller_scope.requester() == ticketry_runs::RunRequester::Person =>
            {
                Some(request_id)
            }
            _ => None,
        };
        let pipeline_owns_workflow = run::Entity::find()
            .filter(run::Column::IssueId.eq(&task_id))
            .filter(run::Column::Status.is_in(["running", "held"]))
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .is_some();
        if pipeline_owns_workflow {
            return if person_request.is_some() {
                Ok(None)
            } else {
                Err("pipeline_already_active".into())
            };
        }
        if let Some(request_id) = person_request {
            // A prepared independent launch keeps its original route even
            // after the Workflow owner finishes.
            if launch_effect::Entity::find()
                .filter(launch_effect::Column::RequestId.eq(request_id))
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .is_some()
                || ticketry_runs::has_live_workflow_run(&self.database, &task_id)
                    .await
                    .map_err(|e| e.to_string())?
                || ticketry_runs::remote_workflow_mac(&self.database, &task_id)
                    .await
                    .map_err(|e| e.to_string())?
                    .is_some()
            {
                return Ok(None);
            }
        }
        let pipeline = decision.pipeline.as_ref().ok_or("launch has no pipeline")?;
        if pipeline.steps.is_empty() {
            return Err("pipeline has no steps".into());
        }
        if !std::path::Path::new(&checkout_path).is_dir() {
            return Err("checkout_unavailable".into());
        }
        let owned = worktree::Entity::find()
            .filter(worktree::Column::TaskId.eq(&task_id))
            .filter(worktree::Column::Ephemeral.eq(true))
            .filter(worktree::Column::Status.is_in(["active", "conflict"]))
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?;
        if let Some(owned) = &owned {
            if owned.path != checkout_path {
                return Err("pipeline checkout does not match owned run worktree".into());
            }
        }
        let pending = run::ActiveModel {
            id: Set(records::id()),
            decision_id: Set(decision.decision_id.clone()),
            issue_id: Set(task_id),
            issue_type_id: Set(records::compact(&decision.issue_type_id)),
            state_id: Set(records::compact(&decision.state_id)),
            workflow_revision: Set(decision.policy_version),
            agent_run_id: Set(agent_run_id),
            worktree_id: Set(owned.map(|w| w.id)),
            checkout_path: Set(checkout_path),
            launch_configuration: Set(serde_json::to_string(decision).map_err(|e| e.to_string())?),
            pipeline_snapshot: Set(serde_json::to_string(pipeline).map_err(|e| e.to_string())?),
            status: Set("running".into()),
            current_step_index: Set(0),
            held_reason: Set(None),
            created_at: Set(records::now()),
            updated_at: Set(records::now()),
        };
        let row = pending
            .insert(&self.database)
            .await
            .map_err(|e| e.to_string())?;
        if start == PipelineStart::Adopt && pipeline.steps[0].kind == StagePipelineStepKind::Agent {
            let mut first = records::pending(&row, &pipeline.steps[0].id, "agent", 1)
                .insert(&self.database)
                .await
                .map_err(|e| e.to_string())?;
            first.status = "running".into();
            first.delivery_marker = Some(first.id.clone());
            records::save(&self.database, first, &row).await?;
            return Ok(Some(row));
        }
        if start == PipelineStart::Adopt {
            return Ok(Some(row));
        }
        drop(_guard);
        self.advance(&row.id).await.map(Some)
    }

    pub async fn get(&self, run_id: &str) -> Result<run::Model, String> {
        run::Entity::find_by_id(run_id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("pipeline run not found".into())
    }

    pub(crate) fn definition(run: &run::Model) -> Result<StagePipelineDefinition, String> {
        serde_json::from_str(&run.pipeline_snapshot).map_err(|e| e.to_string())
    }
    pub(crate) fn decision(run: &run::Model) -> Result<LaunchPolicyDecision, String> {
        serde_json::from_str(&run.launch_configuration).map_err(|e| e.to_string())
    }
}

fn run_lock(id: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    let lock = LOCKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .entry(id.to_owned())
        .or_default()
        .clone();
    lock
}

pub(crate) async fn lock(id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    run_lock(id).lock_owned().await
}

pub(crate) fn try_lock(id: &str) -> Option<tokio::sync::OwnedMutexGuard<()>> {
    run_lock(id).try_lock_owned().ok()
}

pub(crate) fn first_prompt(decision: &LaunchPolicyDecision) -> String {
    let Some(pipeline) = &decision.pipeline else {
        return decision.prompt.clone();
    };
    let Some(step) = pipeline.steps.first() else {
        return decision.prompt.clone();
    };
    format!("{}\n\nPipeline step 1 of {}: {}\n{}\nStep skills: {}\nCall complete_pipeline_step when this step is complete; Ticketry owns the success move.", decision.prompt, pipeline.steps.len(), step.name, step.prompt.as_deref().unwrap_or_default(), step.skills.join(", "))
}
