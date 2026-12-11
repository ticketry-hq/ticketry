use std::sync::{Arc, LazyLock};

use sea_orm::{DatabaseConnection, EntityTrait};

use ticketry_diagnostics as trace;
use ticketry_entities::{issue, session};
use ticketry_launch::{ChatHostSlot, InteractiveLaunchAuthority};
use ticketry_runs::{LaunchPreparationParticipant, RunsServices};
use ticketry_work_management::BoardWorkflowSlot;

use super::checkpoint::LaunchCheckpoints;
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

/// Graph Run mutations serialize per process, not per launch service. Desktop
/// and the GraphQL adapter compose separate launch services for the GraphQL
/// press, MCP, and the reconciler; a per-instance lock let the reconciler's
/// `advance()` claim a child the press was about to launch (CODING-2916).
static GRAPH_RUN_MUTATION_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));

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

    /// Shares the chat host slot, so every holder of this service reaches it.
    pub fn with_chat_host(mut self, slot: ChatHostSlot) -> Self {
        self.chat_host = slot;
        self
    }

    /// The chat host slot this service launches chat runs through.
    pub fn chat_host(&self) -> &ChatHostSlot {
        &self.chat_host
    }

    /// Shares the Board Workflow sender, so automated moves reach a Workflow
    /// chat on another Mac the same way authored moves do.
    pub fn with_board_workflow(mut self, slot: BoardWorkflowSlot) -> Self {
        self.board_workflow = slot;
        self
    }

    /// The Board Workflow sender automated state moves use.
    pub fn board_workflow(&self) -> &BoardWorkflowSlot {
        &self.board_workflow
    }

    /// Select the provider-visible user roots for a disposable launch environment.
    pub fn with_skill_search_environment(
        mut self,
        environment: ticketry_provider::SkillSearchEnvironment,
    ) -> Self {
        self.skill_search_environment = environment;
        self
    }

    /// The one process-wide Graph Run mutation lock, whichever launch service
    /// a Graph Run service was composed with.
    pub fn graph_run_mutation_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&GRAPH_RUN_MUTATION_LOCK)
    }

    /// Compose the interactive launch authority. Without it the service still
    /// serves policy-resolved launches, recovery, and module shells, but
    /// refuses every interactive agent launch.
    pub fn with_authority(mut self, authority: Arc<dyn InteractiveLaunchAuthority>) -> Self {
        self.authority = Some(authority);
        self
    }

    #[doc(hidden)]
    pub fn stopping_once_at(mut self, boundary: TerminalLaunchBoundary) -> Self {
        self.checkpoints = LaunchCheckpoints::stopping_at(boundary);
        self
    }

    pub async fn create(
        &self,
        request: CreateTerminalSession,
    ) -> Result<session::Model, TerminalLaunchError> {
        self.create_inner(request, None).await
    }

    /// Create a module-scoped login shell from the only identities a client is
    /// allowed to choose. Project and launch routing come from the module row.
    pub async fn create_module_shell(
        &self,
        client_request_id: String,
        module_id: String,
        columns: u16,
        rows: u16,
    ) -> Result<session::Model, TerminalLaunchError> {
        let module = issue::Entity::find_by_id(compact(&module_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|row| !row.is_archived && row.r#type == "module")
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::InvalidRequest,
                    "The shell module is unavailable.",
                )
            })?;
        self.create(CreateTerminalSession {
            chat_environment_id: None,
            client_request_id,
            project_id: module.project_id,
            issue_id: module.id.clone(),
            module_id: module.id.clone(),
            target_id: module.id.clone(),
            kind: ticketry_launch::TerminalLaunchKind::Shell,
            provider: None,
            profile: None,
            model: None,
            reasoning: None,
            policy_reference: None,
            prompt: None,
            resume_from_agent_run_id: None,
            automation_attempt_id: None,
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            working_directory_identity: format!("module:{}", compact(&module.id)),
            design_directory_identity: None,
            document_relative_path: None,
            host: None,
            columns,
            rows,
        })
        .await
    }

    /// A plain login shell for one Work Item, opened in that item's worktree.
    /// Project and module ancestry come from the Work Item row, never the
    /// caller, so the shell lands exactly where that item's agent runs do.
    pub async fn create_task_shell(
        &self,
        client_request_id: String,
        issue_id: String,
        module_id: String,
        columns: u16,
        rows: u16,
    ) -> Result<session::Model, TerminalLaunchError> {
        let issue = issue::Entity::find_by_id(compact(&issue_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|row| !row.is_archived && row.r#type != "module")
            .ok_or_else(|| {
                TerminalLaunchError::new(
                    TerminalLaunchErrorCode::InvalidRequest,
                    "The shell Work Item is unavailable.",
                )
            })?;
        // The caller's module is checked against the Work Item's own
        // ancestry by the same invariant every task launch passes.
        self.create(CreateTerminalSession {
            chat_environment_id: None,
            client_request_id,
            project_id: issue.project_id,
            issue_id: issue.id.clone(),
            module_id,
            target_id: issue.id.clone(),
            kind: ticketry_launch::TerminalLaunchKind::TaskShell,
            provider: None,
            profile: None,
            model: None,
            reasoning: None,
            policy_reference: None,
            prompt: None,
            resume_from_agent_run_id: None,
            automation_attempt_id: None,
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            working_directory_identity: format!("task:{}", compact(&issue.id)),
            design_directory_identity: None,
            document_relative_path: None,
            host: None,
            columns,
            rows,
        })
        .await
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

    async fn validate_scope(
        &self,
        request: &CreateTerminalSession,
    ) -> Result<(), TerminalLaunchError> {
        match request.kind {
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => {
                let submitted = issue::Entity::find_by_id(compact(&request.issue_id))
                    .one(&self.database)
                    .await
                    .map_err(storage)?
                    .ok_or_else(|| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope is unavailable.",
                        )
                    })?;
                let module_id = if !submitted.is_archived && submitted.r#type == "module" {
                    submitted.id.clone()
                } else {
                    ticketry_workspace_runtime::resolve_worktree_owner(
                        &self.database,
                        &request.issue_id,
                    )
                    .await
                    .map_err(|_| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope has no module owner.",
                        )
                    })?
                    .module_id
                    .ok_or_else(|| {
                        TerminalLaunchError::new(
                            TerminalLaunchErrorCode::InvalidRequest,
                            "The terminal launch scope has no module owner.",
                        )
                    })?
                };
                if compact(&module_id) != compact(&request.module_id)
                    || compact(&submitted.project_id) != compact(&request.project_id)
                {
                    return Err(TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch module does not match its project.",
                    ));
                }
            }
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::DocumentChat
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => {
                let owner = ticketry_workspace_runtime::resolve_worktree_owner(
                    &self.database,
                    &request.issue_id,
                )
                .await
                .map_err(|_| {
                    TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch Work Item is unavailable.",
                    )
                })?;
                if owner.module_id.as_deref().map(compact).as_deref()
                    != Some(compact(&request.module_id).as_str())
                {
                    return Err(TerminalLaunchError::new(
                        TerminalLaunchErrorCode::InvalidRequest,
                        "The terminal launch module does not own its Work Item.",
                    ));
                }
            }
        }
        let expected_target = match request.kind {
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => compact(&request.issue_id),
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => compact(&request.module_id),
            ticketry_launch::TerminalLaunchKind::DocumentChat => compact(&request.target_id),
        };
        if compact(&request.target_id) != expected_target {
            return Err(TerminalLaunchError::new(
                TerminalLaunchErrorCode::InvalidRequest,
                "The terminal launch target does not match its scope.",
            ));
        }
        let expected_workspace = match request.kind {
            ticketry_launch::TerminalLaunchKind::Task
            | ticketry_launch::TerminalLaunchKind::Automation
            | ticketry_launch::TerminalLaunchKind::TaskShell => {
                format!("task:{}", compact(&request.issue_id))
            }
            ticketry_launch::TerminalLaunchKind::Planning
            | ticketry_launch::TerminalLaunchKind::Instant
            | ticketry_launch::TerminalLaunchKind::Shell => {
                format!("module:{}", compact(&request.module_id))
            }
            ticketry_launch::TerminalLaunchKind::DocumentChat => {
                format!("document:{}", compact(&request.target_id))
            }
        };
        if request.working_directory_identity != expected_workspace {
            return Err(TerminalLaunchError::new(
                TerminalLaunchErrorCode::InvalidRequest,
                "The terminal launch workspace identity does not match its scope.",
            ));
        }
        Ok(())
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

fn interactive_launch_surface(
    request: &CreateTerminalSession,
) -> Option<trace::LaunchRequestSurface> {
    if request.kind.is_shell() || request.resume_from_agent_run_id.is_some() {
        return None;
    }
    if request.provider.is_some() {
        return Some(trace::LaunchRequestSurface::StudioLaunchPicker);
    }
    (request.kind == ticketry_launch::TerminalLaunchKind::Task)
        .then_some(trace::LaunchRequestSurface::DefaultCodingAgent)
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

/// Records what the trace can know from the request itself, before any stage
/// has run. Interactive requests carry no provider yet; authority supplies it.
fn note_requested_launch(request: &CreateTerminalSession) {
    if let Some(attempt) = trace::current() {
        attempt.note(|facts| {
            facts.project_id = Some(request.project_id.clone());
            facts.work_item_id = Some(request.issue_id.clone());
            facts.provider = request.provider.clone();
            facts.model = request.model.clone();
            facts.reasoning = request.reasoning.clone();
            facts.scope = Some(request.kind.scope().to_owned());
        });
    }
}
