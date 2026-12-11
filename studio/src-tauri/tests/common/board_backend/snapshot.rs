use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement,
};
use tempfile::TempDir;

pub(super) async fn snapshot_before_capture(source: &DatabaseConnection) -> TempDir {
    let trigger = source
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT name FROM sqlite_schema WHERE type = 'trigger' AND name GLOB 'board_sync_*' LIMIT 1",
        ))
        .await
        .expect("inspect the source's sync triggers");
    assert!(
        trigger.is_none(),
        "take the paired test baseline before installing capture"
    );

    let directory = tempfile::tempdir().expect("create a paired board data directory");
    let path = directory.path().join("state.db");
    source
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "VACUUM INTO ?",
            [path.to_str().expect("the test path is UTF-8").into()],
        ))
        .await
        .expect("snapshot the source board's committed rows");

    let mut options = ConnectOptions::new("sqlite:state.db?mode=rw");
    options.map_sqlx_sqlite_opts(move |options| options.filename(&path));
    let database = Database::connect(options)
        .await
        .expect("open the isolated snapshot");
    database
        .execute_unprepared(
            "DROP TABLE board_sync_clock;
             DROP TABLE board_sync_changes;
             DROP TABLE board_sync_peers;
             DROP TABLE board_sync_field_stamps;
             DROP TABLE board_sync_frontier;",
        )
        .await
        .expect("clear sync metadata from the isolated snapshot");
    database.close().await.expect("close the isolated snapshot");
    directory
}
