//! A terminal fact releases queue ownership in the same durable transaction.
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, EntityTrait, QueryFilter,
    Statement,
};
use ticketry_entities::merge_turn;

pub(super) async fn release(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
) -> Result<(), DbErr> {
    // Runs also serves profiles without stage pipelines installed.
    let installed = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='merge_turns'".to_owned(),
        ))
        .await?
        .is_some();
    if installed {
        merge_turn::Entity::delete_many()
            .filter(merge_turn::Column::AgentRunId.eq(agent_run_id))
            .exec(transaction)
            .await?;
    }
    Ok(())
}
