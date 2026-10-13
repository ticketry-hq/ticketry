//! Persisted Merge progress is read through generated fields, never a mirrored DTO.
use crate::stage_pipeline_step_attempt;
use sea_orm::{ConnectionTrait, Database, EntityTrait, Schema, Set};
use seaography::{Builder, BuilderContext};

#[tokio::test]
async fn generated_attempt_read_returns_merge_evidence() {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    let backend = db.get_database_backend();
    db.execute_raw(backend.build(
        &Schema::new(backend).create_table_from_entity(stage_pipeline_step_attempt::Entity),
    ))
    .await
    .unwrap();
    stage_pipeline_step_attempt::Entity::insert(stage_pipeline_step_attempt::ActiveModel {
        id: Set("attempt".into()),
        pipeline_run_id: Set("run".into()),
        step_id: Set("merge".into()),
        step_index: Set(2),
        attempt_number: Set(1),
        step_kind: Set("merge".into()),
        purpose: Set("execute".into()),
        status: Set("succeeded".into()),
        created_at: Set("2026-10-13T00:00:00Z".into()),
        updated_at: Set("2026-10-13T00:00:01Z".into()),
        merge_phase: Set(Some("integrated".into())),
        requested_at: Set(Some("2026-10-13T00:00:00Z".into())),
        base_tip: Set(Some("base-sha".into())),
        integrated_range: Set(Some("base-sha..child-sha".into())),
        ..Default::default()
    })
    .exec(&db)
    .await
    .unwrap();
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, db.clone());
    seaography::register_entity!(builder,stage_pipeline_step_attempt,mutation:false);
    let schema = builder.schema_builder().data(db).finish().unwrap();
    let response=schema.execute("{ stagePipelineStepAttempts { nodes { mergePhase baseTip integratedRange requestedAt } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let value = serde_json::to_value(response.data).unwrap();
    let row = &value["stagePipelineStepAttempts"]["nodes"][0];
    assert_eq!(row["mergePhase"], "integrated");
    assert_eq!(row["baseTip"], "base-sha");
    assert_eq!(row["integratedRange"], "base-sha..child-sha");
    assert_eq!(row["requestedAt"], "2026-10-13T00:00:00Z");
}
