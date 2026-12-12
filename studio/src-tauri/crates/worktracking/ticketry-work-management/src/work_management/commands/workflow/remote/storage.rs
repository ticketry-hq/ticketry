//! Private journal for the exact action plan, confirmed effects and committed move.
//! Bound SQL addresses the journal's composite protocol keys without a public model.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};

use super::{CommandError, Plan};

pub(super) async fn load(
    database: &DatabaseTransaction,
    issue_id: &str,
    state_revision: i64,
    destination_id: &str,
    workflow_revision: i32,
) -> Result<Option<(Plan, bool)>, CommandError> {
    let loaded = database.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT plan, confirmed FROM board_workflow_plans
         WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?",
        [issue_id.into(), state_revision.into(), destination_id.into(),
         workflow_revision.into()],
    )).await?;
    loaded
        .map(|row| {
            let body: String = row.try_get("", "plan")?;
            let plan =
                serde_json::from_str(&body).map_err(|error| DbErr::Custom(error.to_string()))?;
            Ok((plan, row.try_get("", "confirmed")?))
        })
        .transpose()
}

pub(super) async fn save(database: &DatabaseTransaction, plan: &Plan) -> Result<(), CommandError> {
    let body = serde_json::to_string(plan).map_err(|error| DbErr::Custom(error.to_string()))?;
    let mut values = plan.identity().to_vec();
    values.push(body.into());
    database.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_workflow_plans (issue_id, state_revision, destination_id, workflow_revision, plan)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(issue_id, state_revision, destination_id, workflow_revision)
         DO UPDATE SET plan = excluded.plan",
        values,
    )).await?;
    Ok(())
}

fn receipt_identity(plan: &Plan, owner_id: &str, run_id: &str) -> Vec<sea_orm::Value> {
    let mut values = plan.identity().to_vec();
    values.extend([owner_id.into(), run_id.into()]);
    values
}

pub(super) async fn end_confirmed(
    database: &impl ConnectionTrait,
    plan: &Plan,
    owner_id: &str,
    run_id: &str,
) -> Result<bool, CommandError> {
    Ok(database.query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_workflow_end_receipts
             WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?
               AND owner_id = ? AND run_id = ?",
            receipt_identity(plan, owner_id, run_id),
        )).await?.is_some())
}

pub(super) async fn confirm_end(
    database: &impl ConnectionTrait,
    plan: &Plan,
    owner_id: &str,
    run_id: &str,
) -> Result<(), CommandError> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO board_workflow_end_receipts
             (issue_id, state_revision, destination_id, workflow_revision, owner_id, run_id)
             VALUES (?, ?, ?, ?, ?, ?)",
            receipt_identity(plan, owner_id, run_id),
        ))
        .await?;
    Ok(())
}

pub(super) async fn confirm(
    database: &impl ConnectionTrait,
    plan: &Plan,
) -> Result<(), CommandError> {
    database.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_workflow_plans SET confirmed = 1
         WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?",
        plan.identity(),
    )).await?;
    Ok(())
}

pub(super) async fn link_occurrence(
    transaction: &DatabaseTransaction,
    plan: &Plan,
    occurrence_id: &str,
) -> Result<(), CommandError> {
    let mut values = vec![occurrence_id.into()];
    values.extend(plan.identity());
    transaction.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_workflow_plans SET occurrence_id = ?
         WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?",
        values,
    )).await?;
    Ok(())
}

pub(in super::super) async fn committed(
    database: &impl ConnectionTrait,
    plan: &Plan,
) -> Result<bool, CommandError> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_workflow_plans
         WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?
           AND occurrence_id IS NOT NULL",
            plan.identity(),
        ))
        .await?
        .is_some())
}

pub(super) async fn release_unfulfilled_handoff(
    database: &impl ConnectionTrait,
    plan: &Plan,
) -> Result<(), CommandError> {
    let mut values = plan.identity().to_vec();
    values.extend([
        plan.owner_id.clone().into(),
        plan.request.run_id.clone().into(),
    ]);
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "DELETE FROM board_workflow_plans
         WHERE issue_id = ? AND state_revision = ? AND destination_id = ? AND workflow_revision = ?
            AND confirmed = 0 AND json_extract(plan, '$.request.action') = 'continue'
            AND json_extract(plan, '$.owner_id') = ? AND json_extract(plan, '$.request.runId') = ?",
            values,
        ))
        .await?;
    Ok(())
}
