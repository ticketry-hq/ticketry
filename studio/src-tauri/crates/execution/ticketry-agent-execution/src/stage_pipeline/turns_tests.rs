use super::{acquire, enqueue, release, MergeTurnRequest};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

async fn fixture() -> DatabaseConnection {
    let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    super::super::storage_migration::install(&db).await.unwrap();
    // Exercise the production FK boundary, not an imitation of the queue table.
    db.execute_unprepared("INSERT INTO stage_pipeline_runs VALUES ('run','decision','issue','type','state',1,NULL,NULL,'/tmp','{}','{}','running',0,NULL,'0','0')").await.unwrap();
    for (attempt, module, time) in [("a", "one", "1"), ("b", "one", "2"), ("c", "two", "3")] {
        db.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
            "INSERT INTO stage_pipeline_step_attempts(id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at) VALUES (?,'run',?,1,1,'merge',?,'waiting','0','0')", [attempt.into(),attempt.into(),attempt.into()])).await.unwrap();
        enqueue(
            &db,
            MergeTurnRequest {
                id: attempt,
                module_id: module,
                issue_id: "issue",
                worktree_id: "tree",
                agent_run_id: "agent",
                step_attempt_id: attempt,
                requested_at: time,
            },
        )
        .await
        .unwrap();
    }
    db
}

#[tokio::test]
async fn fifo_release_and_modules_are_independent() {
    let db = fixture().await;
    assert!(!acquire(&db, "b", "4", "9").await.unwrap());
    assert!(acquire(&db, "a", "4", "9").await.unwrap());
    assert!(!acquire(&db, "a", "4", "9").await.unwrap());
    assert!(!acquire(&db, "b", "4", "9").await.unwrap());
    assert!(acquire(&db, "c", "4", "9").await.unwrap());
    // A failure releases the row, allowing its waiting sibling immediately.
    release(&db, "a").await.unwrap();
    assert!(acquire(&db, "b", "5", "10").await.unwrap());
}

#[tokio::test]
async fn migration_is_idempotent_and_attempt_read_columns_are_additive() {
    let db = fixture().await;
    super::super::storage_migration::install(&db).await.unwrap();
    let rows = db
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA table_info(stage_pipeline_step_attempts)",
        ))
        .await
        .unwrap();
    for expected in [
        "merge_phase",
        "requested_at",
        "base_tip",
        "integrated_range",
        "failure_reason",
    ] {
        assert!(rows
            .iter()
            .any(|row| row.try_get::<String>("", "name").unwrap() == expected));
    }
    assert!(acquire(&db, "a", "4", "9").await.unwrap());
}

#[tokio::test]
async fn concurrent_claims_allow_only_one_module_holder() {
    let db = fixture().await;
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(3));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..2 {
        let db = db.clone();
        let barrier = barrier.clone();
        tasks.spawn(async move {
            barrier.wait().await;
            acquire(&db, "a", "4", "9").await.unwrap()
        });
    }
    barrier.wait().await;
    let a = tasks.join_next().await.unwrap().unwrap();
    let b = tasks.join_next().await.unwrap().unwrap();
    assert_eq!(usize::from(a) + usize::from(b), 1);
}
