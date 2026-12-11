use std::path::Path;

use sea_orm::{ConnectionTrait, DbErr, EntityTrait, QuerySelect};
use ticketry_entities::worktree;

use super::status::registry;

pub(super) async fn checkout_indexed(
    database: &impl ConnectionTrait,
    checkout: &Path,
) -> Result<bool, DbErr> {
    let paths = worktree::Entity::find()
        .select_only()
        .column(worktree::Column::Path)
        .into_tuple::<String>()
        .all(database)
        .await?;
    Ok(paths.iter().any(|path| registry::same_path(path, checkout)))
}
