//! The durable launch backlog: which effects a restart still owes an answer.
//!
//! Only three shapes can outlive a crash — a prepared effect nobody claimed, a
//! claim whose lease expired, and a failure whose cleanup was never proven.
//! Applied and settled failures are finished and are never re-read here.

use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait,
};

use super::entities::{agent_run as agent_run_entity, launch_effect as launch_effect_entity};
use super::repositories::launch_effect;
use super::{timestamp, LaunchEffectRecord, RunHostKind, RunsPersistenceError};

pub async fn due(
    database: &DatabaseConnection,
    limit: u64,
) -> Result<Vec<LaunchEffectRecord>, RunsPersistenceError> {
    due_matching(database, Condition::all(), limit).await
}

/// Due effects of one host. Both the effect and its Agent Run must name the
/// host, so a mismatched pair is never recovered by either host.
pub async fn due_for_host(
    database: &DatabaseConnection,
    host: RunHostKind,
    limit: u64,
) -> Result<Vec<LaunchEffectRecord>, RunsPersistenceError> {
    let runs = agent_run_entity::Entity::find()
        .select_only()
        .column(agent_run_entity::Column::Id)
        .filter(agent_run_entity::Column::Host.eq(host.as_str()))
        .into_query();
    let scope = Condition::all()
        .add(launch_effect_entity::Column::Host.eq(host.as_str()))
        .add(launch_effect_entity::Column::AgentRunId.in_subquery(runs));
    due_matching(database, scope, limit).await
}

async fn due_matching(
    database: &DatabaseConnection,
    scope: Condition,
    limit: u64,
) -> Result<Vec<LaunchEffectRecord>, RunsPersistenceError> {
    let now = timestamp::database_now();
    let backlog = Condition::any()
        .add(launch_effect_entity::Column::State.eq("prepared"))
        .add(launch_effect_entity::Column::State.eq("cleanup_pending"))
        .add(
            Condition::all()
                .add(launch_effect_entity::Column::State.eq("leased"))
                .add(launch_effect_entity::Column::LeaseExpiresAt.lt(now)),
        );
    Ok(launch_effect_entity::Entity::find()
        .filter(backlog)
        .filter(scope)
        .order_by_asc(launch_effect_entity::Column::CreatedAt)
        .order_by_asc(launch_effect_entity::Column::EffectId)
        .limit(limit)
        .all(database)
        .await?
        .into_iter()
        .map(launch_effect)
        .collect())
}
