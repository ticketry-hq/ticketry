use sea_orm::{sea_query::Expr, ColumnTrait, EntityTrait, QueryFilter};

use super::{
    entities::agent_run, LifecycleService, RunsPersistenceError, RunsPersistenceErrorCode,
};

impl LifecycleService {
    /// Record the directory resolved by terminal execution for the command it
    /// is about to spawn. Preparation is a snapshot: checkout integration may
    /// change the destination before the durable effect reaches execution.
    pub async fn record_runtime_directory(
        &self,
        agent_run_id: &str,
        working_directory: &str,
    ) -> Result<(), RunsPersistenceError> {
        if !std::path::Path::new(working_directory).is_absolute() {
            return Err(RunsPersistenceError::new(
                RunsPersistenceErrorCode::InvalidHistory,
                "The runtime working directory must be absolute.",
            ));
        }
        let updated = agent_run::Entity::update_many()
            .col_expr(agent_run::Column::Cwd, Expr::value(working_directory))
            .filter(agent_run::Column::Id.eq(agent_run_id))
            .filter(agent_run::Column::EndedAt.is_null())
            .exec(self.database())
            .await?;
        if updated.rows_affected != 1 {
            return Err(RunsPersistenceError::new(
                RunsPersistenceErrorCode::Conflict,
                "The runtime directory requires an existing active Agent Run.",
            ));
        }
        Ok(())
    }
}
