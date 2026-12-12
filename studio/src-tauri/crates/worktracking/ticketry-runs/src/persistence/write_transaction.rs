//! The one way a Runs command that reads before it writes opens its
//! transaction.
//!
//! The store is WAL SQLite shared with every other Ticketry writer. A
//! deferred transaction that reads first and only then writes must upgrade
//! its read snapshot to the write lock; when another connection committed
//! after that read, or still holds the writer, the upgrade fails at once with
//! "database is locked" and the busy timeout never applies. Reserving the
//! writer at `BEGIN IMMEDIATE` makes the command wait its turn instead.
//!
//! A caller must not wait on another connection's write while it holds this
//! transaction: that other write would queue behind this one until the busy
//! timeout gives up.

use sea_orm::{
    DatabaseConnection, DatabaseTransaction, DbErr, SqliteTransactionMode, TransactionOptions,
    TransactionTrait,
};

pub(crate) async fn begin_write(
    database: &DatabaseConnection,
) -> Result<DatabaseTransaction, DbErr> {
    database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
}
