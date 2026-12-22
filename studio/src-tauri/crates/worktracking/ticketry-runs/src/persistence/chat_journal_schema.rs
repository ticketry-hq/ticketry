//! The chat journal tables, owned here so installation and the default build
//! never depend on the chat host.
//!
//! `t3_thread_commands` records every T3 command id before its first send, so
//! a lost reply is resolved by asking T3 rather than by sending again with new
//! ids. A follow-up keeps its whole payload so recovery can resend it byte for
//! byte; a launch is rebuilt from its launch material and checked against its
//! digest. `t3_cleanup_journal` records that an ended chat run still needs its T3
//! work interrupted; the end transaction writes it, the chat host drains it.
//! `t3_thread_settle_journal` records a closed chat's settlement debt. Its
//! generation fences replies and retries from earlier closes of the same chat.
//! `t3_run_servers` is the ledger of per-run MCP server names: AUTOINCREMENT
//! never hands a deleted seq out again, so a name is never reused, and
//! tombstone rows raise the floor past names found in T3's settings. A ticket
//! launch's own two commands carry `launch_step` 1 (thread.create, kind
//! `launch_thread`) and 2 (its first message), so follow-up replay skips them.
//! A keyed follow-up carries its caller's `delivery_key` (the root Automation
//! Attempt); the partial unique index keeps one row per key and run.
//! `t3_delegations` holds each subtask delegation
//! (`delegation_journal_schema`).
//! None of these tables is in the Runs ownership manifest: the chat-journal
//! installation step owns them.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
};

use super::error::RunsPersistenceError;

pub(crate) const T3_THREAD_COMMANDS_DDL: &str = "
CREATE TABLE IF NOT EXISTS t3_thread_commands (
    command_id TEXT PRIMARY KEY NOT NULL,
    agent_run_id TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('launch_thread', 'dispatch_message', 'interrupt_run')),
    thread_id TEXT NOT NULL,
    message_id TEXT,
    payload_digest TEXT NOT NULL,
    payload TEXT,
    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'accepted', 'rejected')),
    sequence INTEGER,
    error TEXT,
    created_at TEXT NOT NULL,
    settled_at TEXT
);
CREATE INDEX IF NOT EXISTS t3_thread_commands_run_state
    ON t3_thread_commands (agent_run_id, state);
";

pub(crate) const T3_CLEANUP_JOURNAL_DDL: &str = "
CREATE TABLE IF NOT EXISTS t3_cleanup_journal (
    agent_run_id TEXT PRIMARY KEY NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    interrupt_command_id TEXT,
    state TEXT NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'interrupted', 'confirmed', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS t3_cleanup_journal_run_state
    ON t3_cleanup_journal (agent_run_id, state);
";

const T3_THREAD_SETTLE_JOURNAL_DDL: &str = "
CREATE TABLE IF NOT EXISTS t3_thread_settle_journal (
    agent_run_id TEXT PRIMARY KEY NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
    generation TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('owed', 'settled', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at TEXT,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS t3_thread_settle_journal_due
    ON t3_thread_settle_journal (state, next_attempt_at);
";

pub(crate) const T3_RUN_SERVERS_DDL: &str = "
CREATE TABLE IF NOT EXISTS t3_run_servers (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    agent_run_id TEXT UNIQUE NULL REFERENCES agent_runs(id) ON DELETE SET NULL,
    server_name TEXT NOT NULL UNIQUE,
    registered_at TEXT NULL,
    removed_at TEXT NULL,
    tombstone INTEGER NOT NULL DEFAULT 0
);
";

pub(crate) const T3_DELIVERY_KEY_INDEX_DDL: &str = "
CREATE UNIQUE INDEX IF NOT EXISTS t3_thread_commands_delivery_key
    ON t3_thread_commands (agent_run_id, delivery_key)
    WHERE delivery_key IS NOT NULL;
";

/// Creates the journal tables and the `launch_step` and `delivery_key`
/// columns. Idempotent: a store that has them is unchanged. The columns are
/// always added by ALTER TABLE, so fresh and upgraded stores end with the
/// same shape.
pub async fn install_chat_journal_schema(database: &DatabaseConnection) -> Result<(), DbErr> {
    database.execute_unprepared(T3_THREAD_COMMANDS_DDL).await?;
    database.execute_unprepared(T3_CLEANUP_JOURNAL_DDL).await?;
    database
        .execute_unprepared(T3_THREAD_SETTLE_JOURNAL_DDL)
        .await?;
    database.execute_unprepared(T3_RUN_SERVERS_DDL).await?;
    database
        .execute_unprepared(super::delegation_journal_schema::T3_DELEGATIONS_DDL)
        .await?;
    add_column(
        database,
        "launch_step",
        "launch_step INTEGER NOT NULL DEFAULT 0",
    )
    .await?;
    add_column(database, "delivery_key", "delivery_key TEXT NULL").await?;
    database
        .execute_unprepared(T3_DELIVERY_KEY_INDEX_DDL)
        .await?;
    Ok(())
}

/// Adds `definition` to `t3_thread_commands` unless `name` is already there.
async fn add_column(
    database: &DatabaseConnection,
    name: &str,
    definition: &str,
) -> Result<(), DbErr> {
    let present = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_table_info('t3_thread_commands') WHERE name = ?",
            [name.into()],
        ))
        .await?
        .is_some();
    if !present {
        database
            .execute_unprepared(&format!(
                "ALTER TABLE t3_thread_commands ADD COLUMN {definition}"
            ))
            .await?;
    }
    Ok(())
}

/// Records, inside the caller's end transaction, that a chat run's T3 work
/// still has to be interrupted, and withdraws what was never sent: a launch
/// nobody is sending moves to cleanup and pending follow-ups are refused
/// (`chat_launch_withdrawal`). A second end of the same run keeps one row.
pub async fn record_chat_cleanup_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
) -> Result<(), RunsPersistenceError> {
    super::chat_launch_withdrawal::withdraw_unsent_in(transaction, agent_run_id).await?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO t3_cleanup_journal (agent_run_id, state, attempts, updated_at)
             VALUES (?, 'pending', 0, ?)
             ON CONFLICT (agent_run_id) DO NOTHING",
            [agent_run_id.into(), super::timestamp::database_now().into()],
        ))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, TransactionTrait};

    use super::*;

    async fn store() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE agent_runs (id TEXT PRIMARY KEY);
                 INSERT INTO agent_runs VALUES ('run-1');
                 CREATE TABLE runs_launch_effects (
                     effect_id TEXT PRIMARY KEY, agent_run_id TEXT NOT NULL,
                     automation_attempt_id TEXT, host TEXT NOT NULL, state TEXT NOT NULL,
                     lease_owner TEXT, lease_expires_at TEXT, last_error_code TEXT,
                     last_error_message TEXT, updated_at TEXT);",
            )
            .await
            .unwrap();
        database
    }

    async fn tables(database: &DatabaseConnection) -> Vec<String> {
        database
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT sql FROM sqlite_master WHERE name LIKE 't3_%' ORDER BY name".to_owned(),
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "sql").unwrap())
            .collect()
    }

    #[tokio::test]
    async fn installing_twice_leaves_the_same_schema() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        let first = tables(&database).await;
        install_chat_journal_schema(&database).await.unwrap();
        assert_eq!(first.len(), 11, "five tables and six indexes");
        assert_eq!(tables(&database).await, first);
    }

    #[tokio::test]
    async fn the_journal_refuses_an_unknown_run_and_a_bad_state() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        let unknown = database
            .execute_unprepared(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, payload_digest, created_at)
                 VALUES ('c', 'no-such-run', 'launch_thread', 't', 'd', 'now')",
            )
            .await;
        assert!(unknown.is_err(), "FK refuses an unknown run");
        let state = database
            .execute_unprepared(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, payload_digest, state, created_at)
                 VALUES ('c', 'run-1', 'launch_thread', 't', 'd', 'maybe', 'now')",
            )
            .await;
        assert!(state.is_err(), "state is checked");
    }

    #[test]
    fn chat_journals_are_owned_by_chat_journal_step_not_the_manifest() {
        let manifest = super::super::ownership_manifest::ADOPTED_TABLES
            .iter()
            .chain(super::super::ownership_manifest::AUTHORED_TABLES)
            .map(|(table, _)| *table)
            .chain(super::super::schema::AUTHORED_TABLES.iter().copied())
            .collect::<Vec<_>>();
        for journal in [
            "t3_thread_commands",
            "t3_cleanup_journal",
            "t3_run_servers",
            "t3_thread_settle_journal",
            "t3_delegations",
        ] {
            assert!(!manifest.contains(&journal), "{journal} is in the manifest");
        }
    }

    #[tokio::test]
    async fn a_cleanup_is_recorded_once_per_run() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        for _ in 0..2 {
            let transaction = database.begin().await.unwrap();
            record_chat_cleanup_in(&transaction, "run-1").await.unwrap();
            transaction.commit().await.unwrap();
        }
        let rows = database
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT state FROM t3_cleanup_journal".to_owned(),
            ))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].try_get::<String>("", "state").unwrap(), "pending");
    }

    async fn column(database: &DatabaseConnection, sql: &str) -> Vec<String> {
        database
            .query_all_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
            .await
            .unwrap()
            .iter()
            .map(|row| row.try_get_by_index::<String>(0).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn an_end_withdraws_the_launch_nobody_is_sending_and_refuses_follow_ups() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        let live = super::super::timestamp::database_format(
            chrono::Utc::now() + chrono::Duration::minutes(2),
        );
        database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs VALUES ('run-2'), ('run-3'), ('run-4'), ('run-5');
                 INSERT INTO runs_launch_effects
                   (effect_id, agent_run_id, host, state, lease_owner, lease_expires_at)
                 VALUES ('prepared', 'run-1', 't3_thread', 'prepared', NULL, NULL),
                        ('expired', 'run-2', 't3_thread', 'leased', 'o', '2000-01-01 00:00:00'),
                        ('sending', 'run-3', 't3_thread', 'leased', 'o', '{live}'),
                        ('applied', 'run-4', 't3_thread', 'applied', NULL, NULL),
                        ('terminal', 'run-5', 'terminal', 'prepared', NULL, NULL);
                 INSERT INTO t3_thread_commands
                   (command_id, agent_run_id, kind, thread_id, payload_digest, created_at)
                 VALUES ('launch', 'run-1', 'launch_thread', 't', 'd', 'now'),
                        ('follow-up', 'run-1', 'dispatch_message', 't', 'd', 'now'),
                        ('stop', 'run-1', 'interrupt_run', 't', 'd', 'now'),
                        ('other-run', 'run-2', 'dispatch_message', 't', 'd', 'now');"
            ))
            .await
            .unwrap();
        for run in ["run-1", "run-2", "run-3", "run-4", "run-5"] {
            let transaction = database.begin().await.unwrap();
            record_chat_cleanup_in(&transaction, run).await.unwrap();
            transaction.commit().await.unwrap();
        }
        assert_eq!(
            column(
                &database,
                "SELECT effect_id || ':' || state || ':' || COALESCE(lease_owner, '-')
                 FROM runs_launch_effects ORDER BY agent_run_id"
            )
            .await,
            [
                "prepared:cleanup_pending:-",
                "expired:cleanup_pending:-",
                "sending:leased:o",
                "applied:applied:-",
                "terminal:prepared:-",
            ]
        );
        assert_eq!(
            column(
                &database,
                "SELECT command_id || ':' || state FROM t3_thread_commands ORDER BY command_id"
            )
            .await,
            [
                "follow-up:rejected",
                "launch:pending",
                "other-run:rejected",
                "stop:pending"
            ]
        );
    }

    #[tokio::test]
    async fn an_upgraded_journal_keeps_its_rows_with_launch_step_zero() {
        let database = store().await;
        database
            .execute_unprepared(T3_THREAD_COMMANDS_DDL)
            .await
            .unwrap();
        database
            .execute_unprepared(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, payload_digest, created_at)
                 VALUES ('old', 'run-1', 'dispatch_message', 't', 'd', 'now')",
            )
            .await
            .unwrap();
        install_chat_journal_schema(&database).await.unwrap();
        let upgraded = tables(&database).await;
        assert_eq!(
            column(
                &database,
                "SELECT command_id || ':' || launch_step FROM t3_thread_commands"
            )
            .await,
            ["old:0"]
        );
        let fresh = store().await;
        install_chat_journal_schema(&fresh).await.unwrap();
        assert_eq!(tables(&fresh).await, upgraded, "fresh and upgraded match");
    }

    #[tokio::test]
    async fn a_run_server_seq_is_never_handed_out_again() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        database
            .execute_unprepared(
                "INSERT INTO t3_run_servers (server_name) VALUES ('ticketry-r1');
                 DELETE FROM t3_run_servers;
                 INSERT INTO t3_run_servers (server_name) VALUES ('ticketry-r2');",
            )
            .await
            .unwrap();
        assert_eq!(
            column(&database, "SELECT CAST(seq AS TEXT) FROM t3_run_servers").await,
            ["2"]
        );
    }

    #[tokio::test]
    async fn a_delivery_key_owns_one_row_per_run() {
        let database = store().await;
        install_chat_journal_schema(&database).await.unwrap();
        database
            .execute_unprepared("INSERT INTO agent_runs VALUES ('run-2')")
            .await
            .unwrap();
        let insert = |command: &str, run: &str, key: &str| {
            format!(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, payload_digest, created_at,
                  delivery_key)
                 VALUES ('{command}', '{run}', 'dispatch_message', 't', 'd', 'now', {key})"
            )
        };
        for (command, run, key) in [
            ("first", "run-1", "'root-1'"),
            ("other-run", "run-2", "'root-1'"),
            ("unkeyed-1", "run-1", "NULL"),
            ("unkeyed-2", "run-1", "NULL"),
        ] {
            database
                .execute_unprepared(&insert(command, run, key))
                .await
                .unwrap();
        }
        let second = database
            .execute_unprepared(&insert("second", "run-1", "'root-1'"))
            .await;
        assert!(second.is_err(), "one row per key and run");
    }

    #[tokio::test]
    async fn an_upgraded_journal_gains_an_empty_delivery_key() {
        let database = store().await;
        database
            .execute_unprepared(T3_THREAD_COMMANDS_DDL)
            .await
            .unwrap();
        database
            .execute_unprepared(
                "ALTER TABLE t3_thread_commands
                 ADD COLUMN launch_step INTEGER NOT NULL DEFAULT 0;
                 INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, payload_digest, created_at)
                 VALUES ('old', 'run-1', 'dispatch_message', 't', 'd', 'now')",
            )
            .await
            .unwrap();
        install_chat_journal_schema(&database).await.unwrap();
        assert_eq!(
            column(
                &database,
                "SELECT command_id || ':' || COALESCE(delivery_key, '-') FROM t3_thread_commands"
            )
            .await,
            ["old:-"]
        );
        let fresh = store().await;
        install_chat_journal_schema(&fresh).await.unwrap();
        assert_eq!(tables(&fresh).await, tables(&database).await);
    }
}
