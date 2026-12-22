//! Binds a verified delegated child thread to one task-scoped chat run of
//! the subtask, in the Runs launch transaction.
//!
//! The transaction checks again what may have changed while T3 was asked:
//! the parent run is still live and unclosed, the subtask is still an
//! unarchived direct child of the parent's work item in the same project,
//! and nothing else runs on the subtask. It then names the child thread on
//! the new run, marks its launch effect applied (T3 already started it) and
//! the delegation bound. No T3 call happens inside it. The child gets no
//! run server or grant of its own: it inherits the parent's (CDN-4086).

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};
use ticketry_runs::{
    apply_delegated_effect_in, work_item_id_forms, LaunchIntent, LaunchPreparationParticipant,
    PrepareLaunchRequest, PreparedLaunch, RunHostKind, RunSnapshot, RunsPersistenceError,
    RunsPersistenceErrorCode, RunsServices,
};

use crate::delegation_journal::{advance, target_busy, DelegationRow, JournalState};
use crate::delegation_projection::VerifiedChild;

/// What the bind needs from the parent run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindParent {
    pub(crate) issue_id: String,
    pub(crate) project_id: String,
    pub(crate) provider: Option<String>,
    pub(crate) cwd: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) brief: String,
}

struct ChildBinding<'a> {
    row: &'a DelegationRow,
    verified: &'a VerifiedChild,
    parent: &'a BindParent,
}

fn conflict(message: &str) -> RunsPersistenceError {
    RunsPersistenceError::new(RunsPersistenceErrorCode::LaunchConflict, message.to_owned())
}

fn storage(error: sea_orm::DbErr) -> RunsPersistenceError {
    RunsPersistenceError::new(RunsPersistenceErrorCode::Storage, error.to_string())
}

async fn holds(
    transaction: &DatabaseTransaction,
    sql: &str,
    values: Vec<sea_orm::Value>,
) -> Result<bool, RunsPersistenceError> {
    Ok(transaction
        .query_one_raw(Statement::from_sql_and_values(DbBackend::Sqlite, sql, values))
        .await
        .map_err(storage)?
        .is_some())
}

#[async_trait]
impl LaunchPreparationParticipant for ChildBinding<'_> {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if reused {
            return Err(conflict("The delegated child run is already bound."));
        }
        let parent_live = holds(
            transaction,
            "SELECT 1 FROM agent_runs
             WHERE id = ? AND ended_at IS NULL AND closed_at IS NULL",
            vec![self.row.parent_agent_run_id.clone().into()],
        )
        .await?;
        if !parent_live {
            return Err(conflict("The parent run ended before its child was bound."));
        }
        let [target, target_simple] = work_item_id_forms(&self.row.target_issue_id);
        let [parent, parent_simple] = work_item_id_forms(&self.parent.issue_id);
        let still_child = holds(
            transaction,
            "SELECT 1 FROM worktracker_issue
             WHERE id IN (?, ?) AND parent_id IN (?, ?) AND project_id = ?
               AND COALESCE(is_archived, 0) = 0",
            vec![
                target.into(),
                target_simple.into(),
                parent.into(),
                parent_simple.into(),
                self.parent.project_id.clone().into(),
            ],
        )
        .await?;
        if !still_child {
            return Err(conflict(
                "The subtask is no longer an open child of the parent's work item.",
            ));
        }
        if target_busy(transaction, &self.row.target_issue_id, Some(&intent.agent_run_id))
            .await
            .map_err(storage)?
        {
            return Err(conflict("Another run started on the subtask."));
        }
        let named = transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE agent_runs SET t3_environment_id = ?, t3_thread_id = ?
                 WHERE id = ? AND t3_thread_id IS NULL",
                [
                    self.row.environment_id.clone().into(),
                    self.verified.child_thread_id.clone().into(),
                    intent.agent_run_id.clone().into(),
                ],
            ))
            .await
            .map_err(storage)?
            .rows_affected();
        if named != 1 {
            return Err(conflict("The delegated child run already names a thread."));
        }
        apply_delegated_effect_in(
            transaction,
            &intent.effect_id,
            &self.row.environment_id,
            &self.verified.child_thread_id,
        )
        .await?;
        let bound = advance(
            transaction,
            &self.row.command_id,
            JournalState::Bound,
            Some(&self.verified.task_id),
            Some(&self.verified.child_thread_id),
            None,
        )
        .await
        .map_err(storage)?;
        if !bound {
            return Err(conflict("The delegation is no longer open."));
        }
        Ok(())
    }
}

/// Prepares the child's run and effect and binds the delegation, or
/// changes nothing.
pub(crate) async fn bind_child(
    runs: &RunsServices,
    row: &DelegationRow,
    verified: &VerifiedChild,
    parent: &BindParent,
) -> Result<PreparedLaunch, RunsPersistenceError> {
    let request = PrepareLaunchRequest {
        intent: LaunchIntent {
            effect_id: row.child_effect_id.clone(),
            agent_run_id: row.child_agent_run_id.clone(),
            automation_attempt_id: None,
            request_id: format!("delegation:{}", row.command_id),
            project_id: parent.project_id.clone(),
            issue_id: row.target_issue_id.clone(),
            scope: "task".to_owned(),
            provider: parent.provider.clone(),
            target_kind: "task".to_owned(),
            target_id: row.target_issue_id.clone(),
            policy_reference: None,
            host: RunHostKind::T3Thread,
        },
        snapshot: RunSnapshot {
            model: parent.model.clone(),
            launch_model: parent.model.clone(),
            initial_prompt: Some(parent.brief.clone()),
            cwd: parent.cwd.clone(),
            ..RunSnapshot::default()
        },
    };
    runs.effects()
        .prepare_launch_with(
            request,
            &ChildBinding {
                row,
                verified,
                parent,
            },
        )
        .await
}
