//! Recovery crosses the public pipeline seam with real Git checkouts.
use super::stage_pipeline_fixture::Fixture;
use sea_orm::{ConnectionTrait, EntityTrait, Schema, Set};
use std::sync::{Arc, Mutex};
use ticketry_agent_execution::{StagePipelineClock, StagePipelineService};
use ticketry_entities::agent_run;

struct Clock(Mutex<chrono::DateTime<chrono::Utc>>);
impl StagePipelineClock for Clock {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        *self.0.lock().unwrap()
    }
}

#[tokio::test]
async fn merge_hold_ceiling_returns_timeout_feedback_and_releases_waiter() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    f.db.execute_raw(
        backend.build(&Schema::new(backend).create_table_from_entity(agent_run::Entity)),
    )
    .await
    .unwrap();
    for id in ["a", "b"] {
        agent_run::Entity::insert(agent_run::ActiveModel {
            id: Set(format!("agent-{id}")),
            issue_id: Set(id.into()),
            status: Set("running".into()),
            started_at: Set(chrono::Utc::now().to_rfc3339()),
            scope: Set("task".into()),
            launch_unattended: Set(false),
            workflow_chat: Set(true),
            ..Default::default()
        })
        .exec(&f.db)
        .await
        .unwrap();
    }
    let clock = Arc::new(Clock(Mutex::new(chrono::Utc::now())));
    let service =
        StagePipelineService::with_agent_and_clock(f.db.clone(), f.agent.clone(), clock.clone());
    let a = f.child("a", "module").await;
    let b = f.child("b", "module").await;
    let ar = service
        .start(&f.decision("a", "module"), a.to_str().unwrap().into(), None)
        .await
        .unwrap();
    service
        .start(&f.decision("b", "module"), b.to_str().unwrap().into(), None)
        .await
        .unwrap();
    service.complete("agent-a", true, None).await.unwrap();
    service.complete("agent-b", true, None).await.unwrap();
    *clock.0.lock().unwrap() += chrono::Duration::minutes(30);
    assert!(service.reconcile().await.is_empty());
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    assert!(
        prompts
            .iter()
            .any(|(id, p)| id == "b" && p.contains("Merge step")),
        "timeout must admit waiting B: {prompts:?}"
    );
    service.complete("agent-b", true, None).await.unwrap();
    service.advance(&ar.id).await.unwrap();
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    assert!(
        prompts
            .iter()
            .any(|(id, p)| id == "a" && p.contains("30 minute") && p.contains("attempt 2")),
        "timeout must consume one attempt and return feedback: {prompts:?}"
    );
}

#[tokio::test]
async fn expired_missing_holder_releases_waiter_without_spending_an_attempt() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    f.db.execute_raw(
        backend.build(&Schema::new(backend).create_table_from_entity(agent_run::Entity)),
    )
    .await
    .unwrap();
    let clock = Arc::new(Clock(Mutex::new(chrono::Utc::now())));
    let service =
        StagePipelineService::with_agent_and_clock(f.db.clone(), f.agent.clone(), clock.clone());
    let a = f.child("lost", "module").await;
    let b = f.child("next", "module").await;
    let ar = service
        .start(
            &f.decision("lost", "module"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service
        .start(
            &f.decision("next", "module"),
            b.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-lost", true, None).await.unwrap();
    service.complete("agent-next", true, None).await.unwrap();
    *clock.0.lock().unwrap() += chrono::Duration::minutes(31);
    assert!(service.reconcile().await.is_empty());
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "next" && p.contains("Merge step")));
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema
        .execute("{ stagePipelineStepAttempts { nodes { status stepKind attemptNumber } } }")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let evidence = serde_json::to_value(response.data).unwrap();
    assert!(
        evidence["stagePipelineStepAttempts"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["stepKind"] == "merge"
                && r["status"] == "interrupted"
                && r["attemptNumber"] == 1),
        "a missing holder beyond both deadlines must retain its budget: {evidence}"
    );
    service.complete("agent-next", true, None).await.unwrap();
    service.advance(&ar.id).await.unwrap();
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "lost" && p.contains("Merge step (attempt 1 of 3")));
}

#[tokio::test]
async fn merge_renewal_extends_lease_without_resetting_hold_start() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::merge_turn;
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    f.db.execute_raw(
        backend.build(&Schema::new(backend).create_table_from_entity(agent_run::Entity)),
    )
    .await
    .unwrap();
    agent_run::Entity::insert(agent_run::ActiveModel {
        id: Set("agent-renew".into()),
        issue_id: Set("renew".into()),
        status: Set("running".into()),
        started_at: Set("2026-10-13T00:00:00Z".into()),
        scope: Set("task".into()),
        launch_unattended: Set(false),
        workflow_chat: Set(true),
        ..Default::default()
    })
    .exec(&f.db)
    .await
    .unwrap();
    let clock = Arc::new(Clock(Mutex::new("2026-10-13T00:00:00Z".parse().unwrap())));
    let service =
        StagePipelineService::with_agent_and_clock(f.db.clone(), f.agent.clone(), clock.clone());
    let child = f.child("renew", "module").await;
    service
        .start(
            &f.decision("renew", "module"),
            child.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-renew", true, None).await.unwrap();
    *clock.0.lock().unwrap() += chrono::Duration::seconds(30);
    assert!(service.reconcile().await.is_empty());
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, merge_turn, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema
        .execute("{ mergeTurns { nodes { acquiredAt leaseExpiresAt status } } }")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let evidence = serde_json::to_value(response.data).unwrap();
    let turn = &evidence["mergeTurns"]["nodes"][0];
    assert_eq!(turn["status"], "holding");
    assert_eq!(turn["acquiredAt"], "2026-10-13T00:00:00.000000000Z");
    assert_eq!(turn["leaseExpiresAt"], "2026-10-13T00:02:30.000000000Z");
    assert_eq!(
        f.agent.deliveries.lock().unwrap().len(),
        2,
        "renewal must not redeliver Merge"
    );
}

#[tokio::test]
async fn merge_turns_in_different_modules_do_not_wait_for_each_other() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let a = f.child("independenta", "module-a").await;
    let b = f.child("independentb", "module-b").await;
    f.service
        .start(
            &f.decision("independenta", "module-a"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service
        .start(
            &f.decision("independentb", "module-b"),
            b.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    f.service
        .complete("agent-independenta", true, None)
        .await
        .unwrap();
    f.service
        .complete("agent-independentb", true, None)
        .await
        .unwrap();
    let prompts = f.agent.deliveries.lock().unwrap().clone();
    for id in ["independenta", "independentb"] {
        assert!(
            prompts
                .iter()
                .any(|(child, prompt)| child == id && prompt.contains("Merge step")),
            "both modules must acquire before either holder completes: {prompts:?}"
        );
    }
}

#[tokio::test]
async fn expired_pending_holder_releases_waiter_without_spending_an_attempt() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    use seaography::{Builder, BuilderContext};
    use ticketry_entities::stage_pipeline_step_attempt;
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    f.db.execute_raw(
        backend.build(&Schema::new(backend).create_table_from_entity(agent_run::Entity)),
    )
    .await
    .unwrap();
    let clock = Arc::new(Clock(Mutex::new(chrono::Utc::now())));
    let service =
        StagePipelineService::with_agent_and_clock(f.db.clone(), f.agent.clone(), clock.clone());
    let a = f.child("lost", "module").await;
    let b = f.child("next", "module").await;
    let ar = service
        .start(
            &f.decision("lost", "module"),
            a.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service
        .start(
            &f.decision("next", "module"),
            b.to_str().unwrap().into(),
            None,
        )
        .await
        .unwrap();
    service.complete("agent-lost", true, None).await.unwrap();
    service.complete("agent-next", true, None).await.unwrap();
    use sea_orm::{ColumnTrait, QueryFilter};
    stage_pipeline_step_attempt::Entity::update_many()
        .col_expr(
            stage_pipeline_step_attempt::Column::Status,
            sea_orm::sea_query::Expr::value("pending"),
        )
        .col_expr(
            stage_pipeline_step_attempt::Column::MergePhase,
            sea_orm::sea_query::Expr::value("waiting_for_turn"),
        )
        .col_expr(
            stage_pipeline_step_attempt::Column::BaseTip,
            sea_orm::sea_query::Expr::value(None::<String>),
        )
        .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&ar.id))
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("merge"))
        .exec(&f.db)
        .await
        .unwrap();
    *clock.0.lock().unwrap() += chrono::Duration::minutes(31);
    assert!(service.reconcile().await.is_empty());
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "next" && p.contains("Merge step")));
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder, stage_pipeline_step_attempt, mutation: false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema
        .execute("{ stagePipelineStepAttempts { nodes { status stepKind attemptNumber } } }")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let evidence = serde_json::to_value(response.data).unwrap();
    assert!(
        evidence["stagePipelineStepAttempts"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["stepKind"] == "merge"
                && r["status"] == "interrupted"
                && r["attemptNumber"] == 1),
        "a missing holder beyond both deadlines must retain its budget: {evidence}"
    );
    service.complete("agent-next", true, None).await.unwrap();
    service.advance(&ar.id).await.unwrap();
    assert!(f
        .agent
        .deliveries
        .lock()
        .unwrap()
        .iter()
        .any(|(id, p)| id == "lost" && p.contains("Merge step (attempt 1 of 3")));
}
