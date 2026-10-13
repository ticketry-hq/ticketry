//! Claim-time checkout placement; all non-campaign launches keep their existing path.
use super::{GraphRunServiceError, GraphRunServiceErrorCode};
use crate::execution::graph::{ChildSchedulingFacts, ExecutionMode};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use std::path::{Path, PathBuf};
use ticketry_entities::{issue, worktree};
use ticketry_provider::{
    provider_contract, DirectoryTrustContext, DirectoryTrustInspection, DirectoryTrustPreparation,
    Provider,
};
use ticketry_work_management::{LaunchPolicyError, LaunchPolicyResolver};
use ticketry_workspace_runtime::{
    RepositoryLocks, WorkspaceOperationJournal, WorktreeCreateService,
};

pub(super) async fn isolated_children(
    database: &DatabaseConnection,
    root_id: &str,
    mode: ExecutionMode,
    facts: &[ChildSchedulingFacts],
    selected: &[String],
) -> Result<bool, GraphRunServiceError> {
    if mode != ExecutionMode::Parallel
        || !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns)
    {
        return Ok(false);
    }
    if selected.len() > 1 {
        return Ok(true);
    }
    let Some(child) = selected.first() else {
        return Ok(false);
    };
    if facts
        .iter()
        .any(|fact| compact(&fact.child.id) != *child && fact.has_live_work)
    {
        return Ok(true);
    }
    // Archived direct children are absent from candidate facts but retain
    // checkout ownership and may still have live work.
    let siblings = issue::Entity::find()
        .filter(issue::Column::ParentId.eq(root_id))
        .filter(issue::Column::Id.ne(child.clone()))
        .all(database)
        .await?
        .into_iter()
        .map(|item| item.id)
        .collect::<Vec<_>>();
    for sibling in &siblings {
        if crate::execution::graph::has_live_work(database, sibling, None).await? {
            return Ok(true);
        }
    }
    Ok(!worktree::Entity::find()
        .filter(worktree::Column::TaskId.is_in(siblings))
        .filter(worktree::Column::Ephemeral.eq(true))
        .filter(worktree::Column::Status.ne("integrated"))
        .all(database)
        .await?
        .is_empty())
}

/// A create may have committed before trust/launch preparation. Finish that
/// authorized placement even when its former sibling competition has settled.
pub(super) async fn resumes_run_checkout(
    database: &DatabaseConnection,
    mode: ExecutionMode,
    child_id: &str,
) -> Result<bool, GraphRunServiceError> {
    if mode != ExecutionMode::Parallel
        || !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns)
    {
        return Ok(false);
    }
    Ok(worktree::Entity::find()
        .filter(worktree::Column::TaskId.eq(child_id))
        .filter(worktree::Column::Ephemeral.eq(true))
        .filter(worktree::Column::Status.ne("integrated"))
        .one(database)
        .await?
        .is_some())
}

pub(super) async fn place(
    database: &DatabaseConnection,
    policy: &LaunchPolicyResolver,
    child_id: &str,
    operation_id: &str,
    provider: &str,
    module_path: Option<&str>,
) -> Result<bool, GraphRunServiceError> {
    let provider = Provider::try_from(provider).map_err(|error| failure(error.to_string()))?;
    let module_path = module_path.ok_or_else(|| failure("Module folder is missing."))?;
    let executable = (provider == Provider::Claude)
        .then(|| {
            ticketry_tool_discovery::discover_tool(ticketry_tool_discovery::SupportedTool::Claude)
        })
        .and_then(|diagnostic| diagnostic.path.map(PathBuf::from));
    let context = |directory| DirectoryTrustContext {
        directory,
        trust_file: None,
        executable: executable.as_deref(),
    };
    let contract = provider_contract(provider);
    if !matches!(
        contract.inspect_directory_trust(context(Path::new(module_path))),
        DirectoryTrustInspection::Trusted
    ) {
        let error = LaunchPolicyError::rejected("run_worktree_module_untrusted", format!("{} must trust the module folder {module_path} before a parallel run can create a worktree.", provider.slug()));
        policy
            .record_subtree_rejection(child_id, operation_id, &error)
            .await?;
        return Err(error.into());
    }
    let service = WorktreeCreateService::new(
        database.clone(),
        WorkspaceOperationJournal::new(database.clone()),
        Some(
            ticketry_runs::RunsServices::new(database.clone())
                .outbox()
                .events()
                .clone(),
        ),
        RepositoryLocks::shared(),
    );
    let result = service
        .create_run(child_id, operation_id)
        .await
        .map_err(|error| failure(error.to_string()))?;
    let path = result
        .status
        .path
        .as_deref()
        .ok_or_else(|| failure("Run worktree creation did not produce a checkout."))?;
    let trust = match contract.inspect_directory_trust(context(Path::new(path))) {
        DirectoryTrustInspection::Trusted => DirectoryTrustPreparation::AlreadyTrusted,
        DirectoryTrustInspection::ApprovalRequired(approval) => {
            contract.prepare_directory_trust(context(Path::new(path)), Some(&approval))
        }
        other => {
            return Err(failure(format!(
                "Inherited worktree trust refused: {other:?}"
            )))
        }
    };
    if !matches!(
        trust,
        DirectoryTrustPreparation::Prepared | DirectoryTrustPreparation::AlreadyTrusted
    ) {
        return Err(failure(format!(
            "Inherited worktree trust failed: {trust:?}"
        )));
    }
    policy
        .clear_subtree_rejection(child_id, operation_id)
        .await?;
    Ok(result.base_dirty)
}
fn compact(id: &str) -> String {
    uuid::Uuid::parse_str(id)
        .map(|id| id.simple().to_string())
        .unwrap_or_else(|_| id.to_owned())
}
fn failure(message: impl Into<String>) -> GraphRunServiceError {
    GraphRunServiceError::new(
        GraphRunServiceErrorCode::LaunchPolicy,
        "run_worktree_placement_failed",
        message,
    )
}
