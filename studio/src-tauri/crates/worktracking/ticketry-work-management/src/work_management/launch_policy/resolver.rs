use sea_orm::DatabaseConnection;
use ticketry_entities::transition_occurrence;

use super::catalog::CatalogReader;
use super::context::LaunchContextReader;
use super::picked_launches::PickedLaunchSlot;
use super::rows::{canonical_uuid, BindingRow, PolicyReader};
use super::skills::validate_skills;
use super::types::DECISION_VERSION;
use super::{CallerScope, LaunchPolicyDecision, LaunchPolicyError, LaunchPolicyRequest};

#[derive(Clone)]
pub struct LaunchPolicyResolver {
    database: DatabaseConnection,
    picked: PickedLaunchSlot,
}

enum PolicySource<'a> {
    Current,
    PreflightType(&'a str),
    AuthoredMove(&'a transition_occurrence::Model),
}

impl LaunchPolicyResolver {
    pub fn new(database: DatabaseConnection) -> Self {
        Self {
            database,
            picked: PickedLaunchSlot::default(),
        }
    }

    /// Checks chosen accounts, models and Macs through the desktop's slot
    /// before an automatic start is decided.
    pub fn with_picked_launches(mut self, picked: PickedLaunchSlot) -> Self {
        self.picked = picked;
        self
    }

    pub fn picked_launches(&self) -> &PickedLaunchSlot {
        &self.picked
    }

    /// Record a claim-time subtree refusal under the concrete child identity.
    pub async fn record_subtree_rejection(
        &self,
        child_id: &str,
        claim_id: &str,
        error: &LaunchPolicyError,
    ) -> Result<(), LaunchPolicyError> {
        super::rejections::record(
            &self.database,
            CallerScope::Subtree.as_str(),
            &format!("child:{}:{claim_id}", super::rows::compact_uuid(child_id)),
            error,
        )
        .await
    }

    pub async fn clear_subtree_rejection(
        &self,
        child_id: &str,
        claim_id: &str,
    ) -> Result<(), LaunchPolicyError> {
        super::rejections::clear(
            &self.database,
            CallerScope::Subtree.as_str(),
            &format!("child:{}:{claim_id}", super::rows::compact_uuid(child_id)),
        )
        .await
    }

    /// Resolves one launch policy request.
    ///
    /// A refusal is traced here: no launch follows it, so this is the only
    /// place the refusal can be observed. An admission is traced by the
    /// delivery that carries the decision, under that launch's own attempt.
    pub async fn resolve(
        &self,
        request: LaunchPolicyRequest,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        self.resolve_traced(request, PolicySource::Current, None)
            .await
    }

    /// Resolves the launch the task will have once it is `issue_type_id`.
    ///
    /// Run Now converts a Story before launching it, so it must select and
    /// validate the destination type's binding rather than the current one.
    pub async fn resolve_as_issue_type(
        &self,
        request: LaunchPolicyRequest,
        issue_type_id: &str,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        self.resolve_traced(request, PolicySource::PreflightType(issue_type_id), None)
            .await
    }

    /// A verified remote request resolves its initiating Person's preferences
    /// and this backend's WorkItem and Module folder.
    pub async fn resolve_for_person(
        &self,
        request: LaunchPolicyRequest,
        person_id: &str,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        self.resolve_traced(request, PolicySource::Current, Some(person_id))
            .await
    }

    pub(super) async fn resolve_auto_start(
        &self,
        request: LaunchPolicyRequest,
        occurrence: &transition_occurrence::Model,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        self.resolve_traced(request, PolicySource::AuthoredMove(occurrence), None)
            .await
    }

    async fn resolve_traced(
        &self,
        request: LaunchPolicyRequest,
        source: PolicySource<'_>,
        person_id: Option<&str>,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        let scope = request.caller_scope;
        let task_id = request.task_id.clone();
        let outcome = self.resolve_inner(request, source, person_id).await;
        if let Err(error) = &outcome {
            ticketry_diagnostics::requested_by(scope.into(), async {
                if let Some(attempt) = ticketry_diagnostics::current() {
                    attempt.note(|facts| {
                        facts.work_item_id = Some(task_id);
                        facts.scope = Some(scope.as_str().to_owned());
                    });
                }
                ticketry_diagnostics::refused(ticketry_diagnostics::POLICY_EVALUATED, error.code())
                    .record();
            })
            .await;
        }
        outcome
    }

    async fn resolve_inner(
        &self,
        request: LaunchPolicyRequest,
        source: PolicySource<'_>,
        person_id: Option<&str>,
    ) -> Result<LaunchPolicyDecision, LaunchPolicyError> {
        let policy = PolicyReader::new(&self.database);
        if request.chat_environment_id.as_deref().is_some_and(|id| {
            id.trim().is_empty() || id.len() > 255 || id.chars().any(char::is_control)
        }) {
            return Err(rejected(
                "chat_environment_invalid",
                "The selected chat environment is invalid.",
            ));
        }
        let mut task = policy.task(&request.task_id).await?;
        let authored_binding = match source {
            PolicySource::Current => None,
            PolicySource::PreflightType(issue_type_id) => {
                let kind = policy.task_type(&task.project_id, issue_type_id).await?;
                task.issue_type_id = kind.id;
                task.workflow_revision = kind.workflow_revision;
                None
            }
            PolicySource::AuthoredMove(occurrence) => occurrence
                .auto_start_binding
                .as_ref()
                .map(|binding| (occurrence, binding)),
        };
        let state_id = request
            .destination_state_id
            .as_deref()
            .or(task.state_id.as_deref())
            .ok_or_else(|| {
                rejected(
                    "launch_context_incomplete",
                    "A current state is required to resolve agent launch configuration.",
                )
            })?;
        let state = policy.launch_state(&task.project_id, state_id).await?;
        if crate::work_management::closed_state_groups::is_closed_state_group(&state.group) {
            return Err(rejected(
                "ticket_closed",
                "This ticket is closed. Move it to an open state to start an agent.",
            ));
        }
        let binding = if let Some((occurrence, snapshot)) = authored_binding {
            // Only the author has this occurrence. A later catalogue edit cannot
            // replace the binding it committed. Provider and folder reads below
            // still use this Mac's current configuration.
            task.issue_type_id.clone_from(&occurrence.issue_type_id);
            task.workflow_revision = occurrence.workflow_revision;
            Some(
                serde_json::from_value::<BindingRow>(snapshot.clone())
                    .map_err(|error| rejected("launch_policy_storage_failed", error.to_string()))?,
            )
        } else {
            // Occurrences created before binding snapshots use the current catalogue.
            policy.binding(&task.issue_type_id, state_id).await?
        };
        // Just chat takes nothing from the stage but its model, so a stage
        // without a launch binding can still have one.
        let binding = match binding.filter(BindingRow::has_policy) {
            Some(binding) => binding,
            None if request.pick.just_chat => BindingRow::none(),
            None => return Err(binding_missing()),
        };
        let state_name = state.name;
        let prompt = binding.prompt.trim().to_owned();
        if prompt.is_empty() && !request.pick.just_chat {
            return Err(rejected(
                "prompt_not_configured",
                "This launch binding has no resolved prompt; an agent cannot be launched.",
            ));
        }
        let required_skills = validate_skills(&binding.required_skills)?;
        let stage_skills = normalize_stage_skills(&binding.stage_skills)?;
        enforce_door_gate(
            request.caller_scope,
            binding.auto_start,
            binding.subtree_run_enabled,
        )?;

        let pick = super::pick::apply(
            &self.database,
            &policy,
            &request,
            &task,
            state_id,
            person_id,
        )
        .await?;
        let selection = match &pick.choice {
            Some(choice) => super::pick::selection(choice),
            None => {
                CatalogReader::new(&self.database, person_id)
                    .resolve(&binding, request.provider_override.as_deref())
                    .await?
            }
        };
        if request.caller_scope.unattended() && !selection.supports_unattended {
            return Err(rejected(
                "unattended_launch_unsupported",
                format!(
                    "Agent/provider '{}' cannot launch unattended.",
                    selection.provider
                ),
            ));
        }
        let (prompt, required_skills, stage_skills) = if request.pick.just_chat {
            (String::new(), Vec::new(), Vec::new())
        } else {
            (prompt, required_skills, stage_skills)
        };
        let module_link = LaunchContextReader::new(&self.database)
            .resolve(&task)
            .await?;

        let pipeline_enabled =
            ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines)
                && request.provider_override.is_none()
                && pick.choice.is_none()
                && !request.pick.just_chat;
        let pipeline = if pipeline_enabled {
            binding
                .pipeline
                .clone()
                .map(serde_json::from_value::<crate::StagePipelineDefinition>)
                .transpose()
                .map_err(|error| rejected("invalid_pipeline", error.to_string()))?
                .filter(|pipeline| !pipeline.steps.is_empty())
        } else {
            None
        };
        let mut decision = LaunchPolicyDecision {
            chat_environment_id: request.chat_environment_id.clone(),
            version: DECISION_VERSION,
            decision_id: uuid::Uuid::new_v4().simple().to_string(),
            policy_identity: format!("launch-binding:{}", binding.id),
            policy_version: task.workflow_revision,
            caller_scope: request.caller_scope,
            idempotency_key: request.idempotency_key,
            handoff: request.handoff,
            host: pick.host,
            task_id: canonical_uuid(&task.id),
            project_id: canonical_uuid(&task.project_id),
            issue_type_id: canonical_uuid(&task.issue_type_id),
            state_id: canonical_uuid(state_id),
            state_name: Some(state_name),
            prompt,
            required_skills,
            stage_skills,
            provider: selection.provider,
            pipeline,
            profile: selection.profile,
            model: selection.model,
            reasoning: selection.reasoning,
            picked: pick.choice.is_some(),
            account: pick.choice.and_then(|choice| choice.account),
            note: pick.note,
            run_on_mac: pick.run_on_mac,
            module_link,
        };
        if pipeline_enabled {
            super::pipeline::append_run_worktree_merge(&self.database, &mut decision).await?;
        }
        // Automatic starts wait until what they were set to can run. A person
        // starting one sees the same facts in the start box.
        if matches!(
            decision.caller_scope,
            CallerScope::AutoStart | CallerScope::Retry
        ) {
            self.picked.check(&decision).await?;
        }
        Ok(decision)
    }
}

fn normalize_stage_skills(encoded: &str) -> Result<Vec<String>, LaunchPolicyError> {
    let values: Vec<String> = serde_json::from_str(encoded).map_err(|_| {
        rejected(
            "invalid_stage_skills",
            "The stored stage-skill selection is invalid.",
        )
    })?;
    let mut seen = std::collections::HashSet::new();
    Ok(values
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .filter(|value| seen.insert(value.clone()))
        .collect())
}

fn enforce_door_gate(
    scope: CallerScope,
    _auto_start: bool,
    subtree_run_enabled: bool,
) -> Result<(), LaunchPolicyError> {
    match scope {
        CallerScope::Subtree if !subtree_run_enabled => Err(rejected(
            "subtree_run_not_enabled",
            "Subtree execution is not enabled for this launch binding.",
        )),
        _ => Ok(()),
    }
}

fn binding_missing() -> LaunchPolicyError {
    rejected(
        "binding_not_configured",
        "No agent launch binding is configured for this work-item type and current state.",
    )
}

fn rejected(code: &'static str, message: impl Into<String>) -> LaunchPolicyError {
    LaunchPolicyError::rejected(code, message)
}
