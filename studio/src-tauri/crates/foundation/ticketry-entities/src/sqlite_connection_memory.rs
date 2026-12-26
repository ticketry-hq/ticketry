//! How much memory one pooled SQLite connection may keep.
//!
//! SQLite gives every connection its own page cache of about 2 MB, and SQLx
//! keeps up to 100 prepared statements beside it. Ticketry opens several pools
//! on the same few files, so those defaults multiply into tens of megabytes of
//! pages that macOS already holds once in its file cache. A smaller private
//! cache re-reads from there; what a statement returns does not change.

use std::time::Duration;

use sea_orm::{sqlx::sqlite::SqliteConnectOptions, ConnectOptions};

/// Each connection's private page cache. SQLite reads a negative `cache_size`
/// as KiB, so the bound holds for any page size.
const PAGE_CACHE_KIB: u32 = 256;
/// Prepared statements each connection keeps for reuse.
const CACHED_STATEMENTS: usize = 24;
/// How long a connection beyond the pool's minimum may sit unused. SQLx hands
/// connections out in turn, so a longer limit would let one query a second of
/// background polling keep every connection a busy moment opened.
const IDLE_CONNECTION: Duration = Duration::from_secs(2);

/// Bounds what every connection of `options` keeps, then applies `configure`,
/// the pool's own connection settings.
pub fn bound_sqlite_connection_memory<F>(options: &mut ConnectOptions, configure: F)
where
    F: Fn(SqliteConnectOptions) -> SqliteConnectOptions + Send + Sync + 'static,
{
    options
        .idle_timeout(IDLE_CONNECTION)
        .map_sqlx_sqlite_opts(move |options| {
            configure(
                options
                    .statement_cache_capacity(CACHED_STATEMENTS)
                    .pragma("cache_size", format!("-{PAGE_CACHE_KIB}")),
            )
        });
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectOptions, ConnectionTrait, Database, DbBackend, Statement};

    use super::bound_sqlite_connection_memory;

    async fn pragma(database: &impl ConnectionTrait, name: &str) -> i32 {
        database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                format!("PRAGMA {name}"),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get_by_index(0)
            .unwrap()
    }

    #[tokio::test]
    async fn a_connection_keeps_the_bounded_cache_and_its_own_settings() {
        let mut options = ConnectOptions::new("sqlite::memory:");
        bound_sqlite_connection_memory(&mut options, |options| options.foreign_keys(true));
        let database = Database::connect(options).await.unwrap();

        assert_eq!(pragma(&database, "cache_size").await, -256);
        assert_eq!(pragma(&database, "foreign_keys").await, 1);
    }
}
