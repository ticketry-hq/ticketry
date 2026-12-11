//! Preserve distinct projects when offline creation assigns the same key.
//! The old Workspace-removal migration also keeps the older project's key.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

use crate::{apply::ApplyPermit, change::Change};

pub(crate) async fn project_slug(
    permit: &ApplyPermit<'_>,
    change: &Change,
) -> Result<Option<String>, DbErr> {
    let Some(slug) = change.row["slug"].as_str() else {
        return Err(DbErr::Custom("received project has no key".into()));
    };
    let transaction = permit.transaction();
    let collision = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT id, CAST(created_at AS TEXT) AS created_at FROM worktracker_project
             WHERE slug = ? AND id <> ?",
            [slug.into(), change.row_id.clone().into()],
        ))
        .await?;
    let Some(collision) = collision else {
        return Ok(None);
    };
    let existing_id: String = collision.try_get("", "id")?;
    let existing_date: String = collision.try_get("", "created_at")?;
    let incoming_date = change.row["created_at"]
        .as_str()
        .ok_or_else(|| DbErr::Custom("received project has no creation date".into()))?;
    if (existing_date.as_str(), existing_id.as_str()) < (incoming_date, change.row_id.as_str()) {
        return Ok(Some(conflict_slug(slug, &change.row_id)));
    }
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_project SET slug = ? WHERE id = ?",
            [conflict_slug(slug, &existing_id).into(), existing_id.into()],
        ))
        .await?;
    Ok(None)
}

fn conflict_slug(slug: &str, id: &str) -> String {
    let base: String = slug.chars().take(31).collect();
    // This namespace cannot collide with a newly authored three-letter key.
    let compact = id.replace('-', "");
    format!("{base}-{compact}")
}
