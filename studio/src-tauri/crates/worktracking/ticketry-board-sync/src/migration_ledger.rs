//! Collects applied migration identities from the installation's actual ledgers.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

pub(crate) async fn applied(database: &impl ConnectionTrait) -> Result<Vec<String>, DbErr> {
    let mut result = Vec::new();
    let has_django = database
        .query_one_raw(sql(
            "SELECT 1 FROM sqlite_schema WHERE name = 'django_migrations'",
        ))
        .await?
        .is_some();
    if has_django {
        for row in database
            .query_all_raw(sql("SELECT app, name FROM django_migrations ORDER BY id"))
            .await?
        {
            let app: String = row.try_get("", "app")?;
            let name: String = row.try_get("", "name")?;
            result.push(format!("django:{app}:{name}"));
        }
    }
    // Rust migrations record independently in per-capability ledgers. The
    // installation has no global Rust application ordinal, so use the
    // canonical table name and migration identity order across those ledgers.
    for row in database
        .query_all_raw(sql("SELECT DISTINCT schema.name
             FROM sqlite_schema AS schema, pragma_table_info(schema.name) AS columns
             WHERE schema.type = 'table' AND columns.name = 'migration_id'
             ORDER BY schema.name"))
        .await?
    {
        let table: String = row.try_get("", "name")?;
        let identifier = table.replace('"', r#""""#);
        let statement = format!(r#"SELECT migration_id FROM "{identifier}" ORDER BY migration_id"#);
        for migration in database.query_all_raw(sql(&statement)).await? {
            let id: String = migration.try_get("", "migration_id")?;
            result.push(format!("rust:{table}:{id}"));
        }
    }
    Ok(result)
}

fn sql(value: &str) -> Statement {
    Statement::from_string(DbBackend::Sqlite, value.to_owned())
}
