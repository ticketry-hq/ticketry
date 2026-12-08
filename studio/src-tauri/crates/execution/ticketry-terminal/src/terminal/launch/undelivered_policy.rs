//! A due launch (prepared, or leased with an expired lease) whose policy
//! decision is not delivered yet belongs to that decision's delivery, not to
//! recovery.
//!
//! Delivery prepares the destination's Launch Effect, then ends the Work
//! Item's live runs (a chat run's end can take minutes to confirm), and marks
//! the decision delivered only once they are ended (ADR 0013). Recovery that
//! started the prepared effect in that window would put a second agent on
//! the item. Decision replay redelivers an undelivered decision, so recovery
//! adds nothing for it; once delivered, the effect is recoverable again.
//!
//! Work management installs the decision ledger when it opens the database;
//! the terminal crate does not own it. Where it was never installed, no
//! decision exists, so none holds an effect.

use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, EntityName, EntityTrait,
    QueryFilter, QuerySelect, QueryTrait, Statement,
};
use ticketry_entities::{launch_policy_decision, transition_occurrence};

/// True when `request_id` names a recorded decision that replay will still
/// deliver. A delivery requests its launch by the decision id for Run Now
/// and by the idempotency key otherwise; an unclaimed Run Now decision is
/// never replayed, so it does not hold its effect.
pub(super) async fn awaits_policy_delivery(
    database: &DatabaseConnection,
    request_id: &str,
) -> Result<bool, sea_orm::DbErr> {
    if !ledger_installed(database).await? {
        return Ok(false);
    }
    let claimed_run_now = transition_occurrence::Entity::find()
        .select_only()
        .column(transition_occurrence::Column::RunNowDecisionId)
        .filter(transition_occurrence::Column::RunNowDecisionId.is_not_null())
        .into_query();
    let names_request = Condition::any()
        .add(
            Condition::all()
                .add(launch_policy_decision::Column::CallerScope.ne("run_now"))
                .add(launch_policy_decision::Column::IdempotencyKey.eq(request_id)),
        )
        .add(
            Condition::all()
                .add(launch_policy_decision::Column::CallerScope.eq("run_now"))
                .add(launch_policy_decision::Column::DecisionId.eq(request_id))
                .add(launch_policy_decision::Column::DecisionId.in_subquery(claimed_run_now)),
        );
    Ok(launch_policy_decision::Entity::find()
        .filter(launch_policy_decision::Column::DeliveredAt.is_null())
        .filter(names_request)
        .one(database)
        .await?
        .is_some())
}

async fn ledger_installed(database: &DatabaseConnection) -> Result<bool, sea_orm::DbErr> {
    let present = database
        .query_one_raw(Statement::from_sql_and_values(
            database.get_database_backend(),
            "SELECT COUNT(*) AS present FROM sqlite_master WHERE type = 'table' AND name IN (?, ?)",
            [
                launch_policy_decision::Entity.table_name().into(),
                transition_occurrence::Entity.table_name().into(),
            ],
        ))
        .await?
        .map(|row| row.try_get::<i64>("", "present"))
        .transpose()?
        .unwrap_or(0);
    Ok(present == 2)
}
