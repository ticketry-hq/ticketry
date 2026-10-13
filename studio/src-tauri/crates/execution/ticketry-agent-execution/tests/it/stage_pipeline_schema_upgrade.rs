//! The production installer upgrades durable holders without dropping their evidence.
use sea_orm::{ConnectionTrait, Database, EntityTrait};
use ticketry_agent_execution::install_stage_pipeline_schema;
use ticketry_entities::{merge_turn, stage_pipeline_step_attempt as attempt};

#[tokio::test]
async fn recovery_upgrade_retains_holder_and_allows_same_budget_requeue() {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    db.execute_unprepared("PRAGMA foreign_keys=ON")
        .await
        .unwrap();
    db.execute_unprepared(include_str!("../fixtures/pre_merge_recovery.sql"))
        .await
        .unwrap();
    db.execute_unprepared("INSERT INTO stage_pipeline_runs VALUES ('run','decision','issue','type','state',1,NULL,NULL,'/tmp','{}','{}','running',0,NULL,'0','0');
      INSERT INTO stage_pipeline_step_attempts(id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at) VALUES ('a','run','merge',0,1,'merge','execute','running','0','0');
      INSERT INTO merge_turns VALUES ('a','module','issue','tree','agent','a','0','holding','0','1');").await.unwrap();
    let before = merge_turn::Entity::find_by_id("a")
        .one(&db)
        .await
        .unwrap()
        .unwrap();
    install_stage_pipeline_schema(&db).await.unwrap();
    assert_eq!(
        merge_turn::Entity::find_by_id("a")
            .one(&db)
            .await
            .unwrap()
            .unwrap(),
        before
    );
    db.execute_unprepared("UPDATE stage_pipeline_step_attempts SET status='interrupted',merge_phase='blocked_on_base' WHERE id='a';
      INSERT INTO stage_pipeline_step_attempts(id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at,merge_phase,requested_at) VALUES ('b','run','merge',0,1,'merge','execute','pending','1','1','waiting_for_turn','0');").await.unwrap();
    install_stage_pipeline_schema(&db).await.unwrap();
    let rows = attempt::Entity::find().all(&db).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.attempt_number == 1));
    assert!(rows
        .iter()
        .any(|row| row.id == "a" && row.status == "interrupted"));
    assert!(db
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "PRAGMA foreign_key_check"
        ))
        .await
        .unwrap()
        .is_empty());
}
