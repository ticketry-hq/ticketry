//! FIFO admission is one database compare-and-set, guarded by a partial unique index.
use sea_orm::{
    ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, DbErr,
    EntityTrait, QueryFilter, Statement,
};
use ticketry_entities::merge_turn;

pub(crate) struct MergeTurnRequest<'a> {
    pub id: &'a str,
    pub module_id: &'a str,
    pub issue_id: &'a str,
    pub worktree_id: &'a str,
    pub agent_run_id: &'a str,
    pub step_attempt_id: &'a str,
    pub requested_at: &'a str,
}

pub(crate) async fn enqueue(
    db: &DatabaseConnection,
    request: MergeTurnRequest<'_>,
) -> Result<(), DbErr> {
    merge_turn::Entity::insert(merge_turn::ActiveModel {
        id: Set(request.id.into()),
        module_id: Set(request.module_id.into()),
        issue_id: Set(request.issue_id.into()),
        worktree_id: Set(request.worktree_id.into()),
        agent_run_id: Set(request.agent_run_id.into()),
        step_attempt_id: Set(request.step_attempt_id.into()),
        requested_at: Set(request.requested_at.into()),
        status: Set("waiting".into()),
        acquired_at: Set(None),
        lease_expires_at: Set(None),
    })
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(merge_turn::Column::StepAttemptId)
            .do_nothing()
            .to_owned(),
    )
    .do_nothing()
    .exec(db)
    .await?;
    Ok(())
}

pub(crate) async fn acquire(
    db: &DatabaseConnection,
    attempt_id: &str,
    now: &str,
    lease_expires_at: &str,
) -> Result<bool, DbErr> {
    // Expired rows are not stolen: the recovery owner first fences/cancels the old
    // integration effect, then releases its turn. A lease alone cannot fence Git.
    let result = db.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "UPDATE merge_turns SET status='holding',acquired_at=?,lease_expires_at=?
         WHERE step_attempt_id=? AND status='waiting'
         AND NOT EXISTS (SELECT 1 FROM merge_turns holder WHERE holder.module_id=merge_turns.module_id AND holder.status='holding')
         AND id=(SELECT first.id FROM merge_turns first WHERE first.module_id=merge_turns.module_id AND first.status='waiting' ORDER BY first.requested_at,first.id LIMIT 1)",
        [now.into(), lease_expires_at.into(), attempt_id.into()])).await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn release(db: &DatabaseConnection, attempt_id: &str) -> Result<(), DbErr> {
    merge_turn::Entity::delete_many()
        .filter(merge_turn::Column::StepAttemptId.eq(attempt_id))
        .exec(db)
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;

/// Renew a still-owned turn without touching its original hold deadline.
pub(crate) async fn renew(
    db: &DatabaseConnection,
    attempt_id: &str,
    expires_at: &str,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE merge_turns SET lease_expires_at=? WHERE step_attempt_id=? AND status='holding'",
        [expires_at.into(), attempt_id.into()],
    ))
    .await?;
    Ok(())
}

pub(crate) async fn bind_agent(
    db: &DatabaseConnection,
    attempt_id: &str,
    agent_run_id: &str,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE merge_turns SET agent_run_id=? WHERE step_attempt_id=? AND status='holding'",
        [agent_run_id.into(), attempt_id.into()],
    ))
    .await?;
    // The new process can end before delivery returns, while the turn still
    // names its predecessor. Bind first, then observe durable liveness: an end
    // before binding is caught here; an end after binding deletes this row in
    // the terminal fact's transaction.
    if db
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='agent_runs'".to_owned(),
        ))
        .await?
        .is_some()
    {
        if ticketry_entities::agent_run::Entity::find_by_id(agent_run_id)
            .one(db)
            .await?
            .is_some_and(|run| run.ended_at.is_some())
        {
            release(db, attempt_id).await?;
        }
    }
    Ok(())
}
