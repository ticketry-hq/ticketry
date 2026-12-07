use sea_orm::ConnectionTrait;

use super::*;
use crate::test_store;

/// The fixture store, upgraded with the two handshake columns, and one live
/// chat run in `worktree`.
async fn store(worktree: &str) -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = test_store::open().await;
    database
        .execute_unprepared(
            "ALTER TABLE agent_runs ADD COLUMN mcp_handshake_at TEXT;
             ALTER TABLE agent_runs ADD COLUMN mcp_handshake_cwd TEXT;",
        )
        .await
        .unwrap();
    test_store::insert_chat_run(&database, "run-1", "env-1", Some("thread-1")).await;
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE agent_runs SET cwd = ?, scope = 'task' WHERE id = 'run-1'",
            [worktree.into()],
        ))
        .await
        .unwrap();
    (directory, database)
}

async fn handshake(database: &DatabaseConnection, cwd: &str) {
    assert!(
        ticketry_runs::record_first_mcp_handshake(database, "run-1", Some(cwd))
            .await
            .unwrap()
    );
}

async fn text(database: &DatabaseConnection, column: &str) -> Option<String> {
    test_store::scalar::<Option<String>>(
        database,
        &format!("SELECT {column} FROM agent_runs WHERE id = 'run-1'"),
    )
    .await
    .flatten()
}

#[test]
fn first_turn_check_table() {
    let worktree = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let here = worktree.path().to_str().unwrap();
    let resolved = worktree.path().canonicalize().unwrap();
    let resolved = resolved.to_str().unwrap();
    let elsewhere = other.path().to_str().unwrap();
    for (handshake, bridge, folder, expected) in [
        (None, None, Some(here), FirstTurn::NotReached),
        (None, Some(here), Some(here), FirstTurn::NotReached),
        (Some("t"), Some(here), Some(here), FirstTurn::Reached),
        // macOS temp folders sit behind a symlink: the bridge sends the
        // resolved path, the run stores the one it was given.
        (Some("t"), Some(resolved), Some(here), FirstTurn::Reached),
        (
            Some("t"),
            Some(elsewhere),
            Some(here),
            FirstTurn::WrongFolder,
        ),
        // Nothing to compare: an older bridge or a run without a folder.
        (Some("t"), None, Some(here), FirstTurn::Reached),
        (Some("t"), Some(here), None, FirstTurn::Reached),
    ] {
        assert_eq!(
            first_turn(handshake, bridge, folder),
            expected,
            "{handshake:?} {bridge:?} {folder:?}"
        );
    }
}

#[tokio::test]
async fn first_turn_check_reached_changes_nothing() {
    let worktree = tempfile::tempdir().unwrap();
    let folder = worktree.path().to_str().unwrap();
    let (_directory, database) = store(folder).await;
    handshake(
        &database,
        &worktree.path().canonicalize().unwrap().to_string_lossy(),
    )
    .await;

    assert_eq!(
        check_first_turn(&RunsServices::new(database.clone()), &database, "run-1")
            .await
            .unwrap(),
        FirstTurn::Reached
    );
    assert_eq!(text(&database, "attention_reason").await, None);
    assert_eq!(text(&database, "ended_at").await, None);
}

#[tokio::test]
async fn first_turn_check_not_reached_keeps_the_run_and_says_why() {
    let worktree = tempfile::tempdir().unwrap();
    let (_directory, database) = store(worktree.path().to_str().unwrap()).await;

    for _ in 0..2 {
        assert_eq!(
            check_first_turn(&RunsServices::new(database.clone()), &database, "run-1")
                .await
                .unwrap(),
            FirstTurn::NotReached
        );
    }
    assert_eq!(
        text(&database, "attention_reason").await.as_deref(),
        Some(UNREACHED_REASON)
    );
    assert_eq!(text(&database, "ended_at").await, None, "D-9: not ended");
    let marks = test_store::scalar::<i64>(
        &database,
        "SELECT COUNT(*) FROM runs_status_events
         WHERE agent_run_id = 'run-1' AND event_kind = 'agent_run.lifecycle'
           AND json_extract(payload, '$.attentionReason') = 'ticketry_mcp_unreached'",
    )
    .await
    .unwrap();
    assert_eq!(marks, 1, "one event carries the reason");
}

#[tokio::test]
async fn first_turn_check_wrong_folder_ends_the_run_once() {
    let worktree = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let (_directory, database) = store(worktree.path().to_str().unwrap()).await;
    handshake(&database, other.path().to_str().unwrap()).await;

    assert_eq!(
        check_first_turn(&RunsServices::new(database.clone()), &database, "run-1")
            .await
            .unwrap(),
        FirstTurn::WrongFolder
    );
    assert!(text(&database, "ended_at").await.is_some());
    assert_eq!(
        text(&database, "error").await.as_deref(),
        Some(FOLDER_MISMATCH)
    );
    // An ended run is left alone: no second end fact.
    assert_eq!(
        check_first_turn(&RunsServices::new(database.clone()), &database, "run-1")
            .await
            .unwrap(),
        FirstTurn::Reached
    );
    let ends = test_store::scalar::<i64>(
        &database,
        "SELECT COUNT(*) FROM runs_status_events
         WHERE agent_run_id = 'run-1' AND event_kind = 'agent_run.terminal'",
    )
    .await
    .unwrap();
    assert_eq!(ends, 1);
    let cleanups = test_store::scalar::<i64>(
        &database,
        "SELECT COUNT(*) FROM t3_cleanup_journal WHERE agent_run_id = 'run-1'",
    )
    .await
    .unwrap();
    assert_eq!(cleanups, 1, "the cleanup interrupts the thread");
}
