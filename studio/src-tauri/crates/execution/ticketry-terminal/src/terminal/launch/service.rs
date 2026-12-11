use std::sync::Arc;

use sea_orm::{DatabaseConnection, EntityTrait};

use ticketry_diagnostics as trace;
use ticketry_entities::{issue, session};
use ticketry_launch::{ChatHostSlot, InteractiveLaunchAuthority};
use ticketry_runs::{LaunchPreparationParticipant, RunsServices};
use ticketry_work_management::BoardWorkflowSlot;

use super::checkpoint::LaunchCheckpoints;
use super::launch_trace::{interactive_launch_surface, note_requested_launch};
use super::material::PreparedMaterial;
use super::{TerminalLaunchBoundary, TerminalLaunchCheckpoint, TerminalLaunchRuntime};
use ticketry_launch::{CreateTerminalSession, TerminalLaunchError, TerminalLaunchErrorCode};

pub struct AcceptedTerminalLaunch {
    material: PreparedMaterial,
    pub agent_run_id: String,
    effect_state: String,
    /// The same client request was prepared before; nothing new was written.
    reused: bool,
}

impl AcceptedTerminalLaunch {
    pub(crate) fn reused(&self) -> bool {
        self.reused
    }

    pub(crate) fn effect_id(&self) -> &str {
        &self.material.effect_id
    }
}

#[derive(Clone)]
pub struct TerminalLaunchService {
    pub(super) database: DatabaseConnection,
    pub(super) runs: RunsServices,
    pub(super) runtime: Arc<dyn TerminalLaunchRuntime>,
    /// Resolves the launch material an interactive request is allowed to run
    /// with. A service composed without one cannot accept an interactive
    /// agent launch at all: there is no caller-supplied fallback.
    pub(super) authority: Option<Arc<dyn InteractiveLaunchAuthority>>,
    pub(super) lease_owner: String,
    pub(super) checkpoints: LaunchCheckpoints,
    pub(super) skill_search_environment: ticketry_provider::SkillSearchEnvironment,
    /// The shared late-bound chat host; empty unless one is composed in.
    pub(super) chat_host: ChatHostSlot,
    /// The shared Board Workflow sender. Pipeline success moves go through
    /// it so a Workflow chat on another Mac is asked to end or continue.
    pub(super) board_workflow: BoardWorkflowSlot,
}

impl TerminalLaunchService {
    pub fn new(database: DatabaseConnection, runtime: Arc<dyn TerminalLaunchRuntime>) -> Self {
        Self {
            runs: RunsServices::new(database.clone()),
            database,
            runtime,
            authority: None,
            lease_owner: uuid::Uuid::new_v4().simple().to_string(),
            checkpoints: LaunchCheckpoints::default(),
            skill_search_environment: ticketry_provider::SkillSearchEnvironment::from_process(),
            chat_host: ChatHostSlot::new(),
            board_workflow: BoardWorkflowSlot::default(),
        }
    }

    pub async fn create(
        &self,
        request: CreateTerminalSession,
    ) -> Result<session::Model, TerminalLaunchError> {
        self.create_inner(request, None).await
    }

    pub async fn prepare(
        &self,
        request: CreateTerminalSession,
    ) -> Result<AcceptedTerminalLaunch, TerminalLaunchError> {
        self.prepare_inner(request, None, None).await
    }

    pub async fn prepare_policy(
        &self,
        request: CreateTerminalSession,
        launch_state: Option<String>,
    ) -> Result<AcceptedTerminalLaunch, TerminalLaunchError> {
        self.prepare_inner(request, None, Some(launch_state)).await
    }

    pub async fn prepare_with_participant(
        &self,
        request: CreateTerminalSession,
        participant: &dyn LaunchPreparationParticipant,
    ) -> Result<AcceptedTerminalLaunch, TerminalLaunchError> {
        self.prepare_inner(request, Some(participant), None).await
    }

    pub async fn execute_accepted(
        &self,
        accepted: AcceptedTerminalLaunch,
    ) -> Result<session::Model, TerminalLaunchError> {
        if accepted.effect_state == "applied" {
            return self.respond(&accepted.agent_run_id).await;
        }
        let row = accepted.material.load(&self.database).await?;
        let effect_id = row.effect_id.clone();
        match self.execute(row).await {
            Err(error) if error.code == TerminalLaunchErrorCode::EffectBusy => {
                self.await_dispatch_acknowledgement(&effect_id, &accepted.agent_run_id)
                    .await
            }
            result => result,
        }
    }

    async fn create_inner(
        &self,
        request: CreateTerminalSession,
        participant: Option<&dyn LaunchPreparationParticipant>,
    ) -> Result<session::Model, TerminalLaunchError> {
        let accepted = self.prepare_inner(request, participant, None).await?;
        self.execute_accepted(accepted).await
    }

    /// Every launch enters here, so this is where the launch attempt identity
    /// the trace keys on is established. A launch whose surface named itself
    /// keeps that surface; one that did not is traced as unknown rather than
    /// left untraced.
    pub(crate) async fn prepare_inner(
        &self,
        request: CreateTerminalSession,
        participant: Option<&dyn LaunchPreparationParticipant>,
        policy_launch_state: Option<Option<String>>,
    ) -> Result<AcceptedTerminalLaunch, TerminalLaunchError> {
        let attempt = trace::current()
            .unwrap_or_else(|| trace::LaunchAttempt::beginning_at(trace::LaunchSurface::Unknown));
        trace::within(
            attempt,
            self.prepare_traced(request, participant, policy_launch_state),
        )
        .await
    }

    async fn prepare_traced(
        &self,
        request: CreateTerminalSession,
        participant: Option<&dyn LaunchPreparationParticipant>,
        policy_launch_state: Option<Option<String>>,
    ) -> Result<AcceptedTerminalLaunch, TerminalLaunchError> {
        note_requested_launch(&request);
        if let Err(error) = request.validate_identity_and_geometry() {
            trace::refused(trace::REQUESTED, error.code_str()).record();
            return Err(error);
        }
        trace::admitted(trace::REQUESTED).record();
        if participant.is_none() && policy_launch_state.is_none() {
            if let Some(surface) = interactive_launch_surface(&request) {
                trace::LaunchRequestedRecord {
                    launch_attempt_id: &request.client_request_id,
                    surface,
                    project_id: Some(&request.project_id),
                    work_item_id: Some(&request.issue_id),
                    provider_slug: request.provider.as_deref(),
                    model: request.model.as_deref(),
                    reasoning_level: request.reasoning.as_deref(),
                    scope: Some(request.kind.scope()),
                }
                .record();
            }
        }
        crate::terminal::resume::validate_resume_request(&self.database, &request).await?;
        self.validate_scope(&request).await?;
        // A chat run never touches the terminal runtime; its folder is proven
        // when the working directory is resolved below.
        if request.host != Some(ticketry_runs::RunHostKind::T3Thread) {
            self.runtime.preflight(&request).await?;
        }
        // A launch that did not arrive with resolved policy is interactive:
        // its provider, model, reasoning, prompt, required skills, and
        // document identity are rebuilt from authority before anything is
        // persisted, so the caller's copies never reach durable material.
        let request = if participant.is_none() && policy_launch_state.is_none() {
            self.resolve_material(request).await?
        } else {
            request
        };
        request.validate()?;
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::RequestValidated)
            .await?;

        let launch_state = match policy_launch_state {
            Some(snapshot) => snapshot,
            None => self.resolve_launch_state(&request).await?,
        };
        let warning = self.stage_skill_warning(&request).await;
        let working_directory = self.working_directory(&request).await?;
        let material = PreparedMaterial::new(&request, launch_state, warning, working_directory);
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::MaterialPrepared)
            .await?;
        let prepared = match participant {
            Some(participant) => {
                let combined = material.with(participant);
                self.runs
                    .effects()
                    .prepare_launch_with(material.runs_request(), &combined)
                    .await?
            }
            None => {
                self.runs
                    .effects()
                    .prepare_launch_with(material.runs_request(), &material)
                    .await?
            }
        };
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::EffectPrepared)
            .await?;

        trace::attempt_committed(&material.agent_run_id);

        Ok(AcceptedTerminalLaunch {
            agent_run_id: material.agent_run_id.clone(),
            material,
            effect_state: prepared.effect.state,
            reused: prepared.reused,
        })
    }

    async fn resolve_launch_state(
        &self,
        request: &CreateTerminalSession,
    ) -> Result<Option<String>, TerminalLaunchError> {
        if !matches!(
            request.kind,
            ticketry_launch::TerminalLaunchKind::Task
                | ticketry_launch::TerminalLaunchKind::Automation
        ) {
            return Ok(None);
        }
        let row = issue::Entity::find_by_id(compact(&request.issue_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::InvalidRequest,
                    "The terminal launch Work Item is unavailable.",
                )
            })?;
        let Some(state_id) = row.state_id else {
            return Ok(None);
        };
        ticketry_entities::state::Entity::find_by_id(state_id)
            .one(&self.database)
            .await
            .map_err(storage)
            .map(|state| state.map(|state| state.name))
    }

    pub(super) async fn authoritative(
        &self,
        run_id: &str,
    ) -> Result<session::Model, TerminalLaunchError> {
        session::Entity::find_by_id(run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::Conflict,
                    "The applied launch has no authoritative Terminal Session.",
                )
            })
    }

    pub(super) async fn respond(
        &self,
        run_id: &str,
    ) -> Result<session::Model, TerminalLaunchError> {
        let authoritative = self.authoritative(run_id).await?;
        self.checkpoints
            .checkpoint(TerminalLaunchBoundary::ResponseReady)
            .await?;
        Ok(authoritative)
    }
}

pub(super) fn compact(value: &str) -> String {
    uuid::Uuid::parse_str(value)
        .map(|value| value.simple().to_string())
        .unwrap_or_else(|_| value.to_owned())
}

pub(super) fn storage(error: sea_orm::DbErr) -> TerminalLaunchError {
    TerminalLaunchError::new(
        TerminalLaunchErrorCode::Storage,
        format!("Terminal launch storage failed: {error}"),
    )
}
