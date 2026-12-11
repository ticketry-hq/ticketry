//! Terminal facts during a real check cannot leave Merge stranded between phases.
use super::stage_pipeline_fixture::Fixture;
use sea_orm::{ConnectionTrait, EntityTrait, Schema, Set};
use seaography::{Builder, BuilderContext};
use ticketry_entities::{agent_run, session, stage_pipeline_step_attempt};

#[tokio::test]
async fn ended_holder_during_merge_check_requeues_without_spending_an_attempt() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    for statement in [
        Schema::new(backend).create_table_from_entity(agent_run::Entity),
        Schema::new(backend).create_table_from_entity(session::Entity),
    ] {
        f.db.execute_raw(backend.build(&statement)).await.unwrap();
    }
    let child = f.child("orphan", "module").await;
    agent_run::Entity::insert(agent_run::ActiveModel {
        id: Set("agent-orphan".into()),
        issue_id: Set("orphan".into()),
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
    let hold = f._root.path().join("hold-check");
    let ready = f._root.path().join("check-ready");
    let mut decision = f.decision("orphan", "module");
    decision.pipeline.as_mut().unwrap().steps[1].command = Some(format!(
        "if test -f '{}'; then touch '{}'; while test -f '{}'; do sleep 0.01; done; fi",
        hold.display(),
        ready.display(),
        hold.display()
    ));
    let run = f
        .service
        .start(&decision, child.to_str().unwrap().into(), None)
        .await
        .unwrap();
    f.service
        .complete("agent-orphan", true, None)
        .await
        .unwrap();
    std::fs::write(&hold, "hold").unwrap();
    let service = f.service.clone();
    let completion =
        tokio::spawn(async move { service.complete("agent-orphan", true, None).await });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while !ready.exists() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Merge check must signal that it is actively waiting");
    ticketry_runs::RunsServices::new(f.db.clone())
        .lifecycle()
        .apply_terminal_fact(ticketry_runs::TerminalFact {
            agent_run_id: "agent-orphan".into(),
            outcome: ticketry_runs::TerminalOutcome::Terminated,
            occurred_at: chrono::Utc::now().to_rfc3339(),
            exit_code: None,
        })
        .await
        .unwrap();
    std::fs::remove_file(&hold).unwrap();
    completion.await.unwrap().unwrap();
    assert!(f.service.reconcile().await.is_empty());
    let context = Box::leak(Box::new(BuilderContext::default()));
    let mut builder = Builder::new(context, f.db.clone());
    seaography::register_entity!(builder,stage_pipeline_step_attempt,mutation:false);
    let schema = builder
        .schema_builder()
        .data(f.db.clone())
        .finish()
        .unwrap();
    let response = schema
        .execute("{ stagePipelineStepAttempts { nodes { status mergePhase attemptNumber } } }")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let after = serde_json::to_value(response.data).unwrap();
    assert!(
        after["stagePipelineStepAttempts"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["status"] == "pending"
                && r["mergePhase"] == "waiting_for_turn"
                && r["attemptNumber"] == 1),
        "orphan checking phase must recover without an agent attempt: {after}"
    );
    assert_eq!(f.service.get(&run.id).await.unwrap().status, "running");
}
