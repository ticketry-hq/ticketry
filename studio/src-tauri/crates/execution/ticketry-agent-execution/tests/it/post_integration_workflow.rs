//! Configure a real handoff edge and resolve its committed auto-start.
use sea_orm::{DatabaseConnection, EntityTrait, Set};
use ticketry_entities::{issue_type, state};
use ticketry_work_management::{
    create_transition, patch_launch_binding, pending, prepare_pending_auto_starts, transition,
    LaunchPolicyDecision, LaunchPolicyResolver, NewTransition, PatchLaunchBinding, PatchValue,
    StagePipelineDefinition, StagePipelineStep, StagePipelineStepKind, TransitionOrigin,
    TransitionWorkItem,
};

const TYPE: &str = "00000000000000000000000000089304";
const IMPLEMENT: &str = "00000000000000000000000000089302";
const REVIEW: &str = "00000000000000000000000000002968";
const DONE: &str = "00000000000000000000000000002969";

pub async fn review_decision(
    db: &DatabaseConnection,
    task_id: &str,
    project_id: &str,
    pipeline: bool,
) -> LaunchPolicyDecision {
    let now = chrono::Utc::now().naive_utc();
    for (id, name) in [(REVIEW, "Review"), (DONE, "Done")] {
        state::Entity::insert(state::ActiveModel {
            id: Set(id.into()),
            project_id: Set(project_id.into()),
            name: Set(name.into()),
            group: Set(if id == DONE { "completed" } else { "started" }.into()),
            color: Set(String::new()),
            sort_order: Set(10),
            is_protected: Set(false),
            created_at: Set(now),
            updated_at: Set(now),
        })
        .exec(db)
        .await
        .unwrap();
    }
    for (from, to, handoff) in [(IMPLEMENT, REVIEW, true), (REVIEW, DONE, false)] {
        let revision = issue_type::Entity::find_by_id(TYPE)
            .one(db)
            .await
            .unwrap()
            .unwrap()
            .workflow_revision;
        create_transition(
            db,
            NewTransition {
                issue_type_id: TYPE.into(),
                from_state_id: from.into(),
                to_state_id: to.into(),
                agent_allowed: true,
                handoff,
                workflow_revision: revision,
            },
        )
        .await
        .unwrap();
    }
    let revision = issue_type::Entity::find_by_id(TYPE)
        .one(db)
        .await
        .unwrap()
        .unwrap()
        .workflow_revision;
    let pipeline = pipeline.then(|| StagePipelineDefinition {
        version: 1,
        success_state_id: DONE.into(),
        steps: vec![StagePipelineStep {
            id: "00000000-0000-0000-0000-000000002970".into(),
            kind: StagePipelineStepKind::Agent,
            name: "Review".into(),
            prompt: Some("Review merged work".into()),
            skills: vec![],
            command: None,
            timeout_seconds: None,
        }],
    });
    patch_launch_binding(
        db,
        PatchLaunchBinding {
            issue_type_id: TYPE.into(),
            state_id: REVIEW.into(),
            workflow_revision: revision,
            prompt: PatchValue::Value("Review merged work".into()),
            required_skills: PatchValue::Value(vec![]),
            stage_skills: PatchValue::Value(vec![]),
            pipeline: pipeline
                .map(|value| PatchValue::Value(serde_json::to_value(value).unwrap()))
                .unwrap_or(PatchValue::Null),
            profile: PatchValue::Null,
            model_id: PatchValue::Value("00000000000000000000000000089371".into()),
            reasoning_id: PatchValue::Null,
            auto_start: PatchValue::Value(true),
            subtree_run_enabled: PatchValue::Value(false),
        },
    )
    .await
    .unwrap();
    transition(
        db,
        TransitionWorkItem {
            id: task_id.into(),
            target_state_id: REVIEW.into(),
            origin: TransitionOrigin::Pipeline,
        },
        None,
    )
    .await
    .unwrap();
    let prepared = prepare_pending_auto_starts(db, &LaunchPolicyResolver::new(db.clone()), 10)
        .await
        .unwrap();
    assert_eq!(
        prepared.len(),
        1,
        "the real Review edge must prepare one auto-start"
    );
    let decisions = pending(db, 10).await.unwrap();
    assert_eq!(
        decisions, prepared,
        "read back the authoritative durable decision"
    );
    let decision = decisions.into_iter().next().unwrap();
    assert!(decision.handoff);
    assert_eq!(decision.state_name.as_deref(), Some("Review"));
    assert_eq!(
        decision.caller_scope,
        ticketry_work_management::CallerScope::AutoStart
    );
    decision
}
