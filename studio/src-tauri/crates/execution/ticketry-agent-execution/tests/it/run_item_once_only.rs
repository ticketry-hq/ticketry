//! A Run item asked for by name: the same request identity reaches one run
//! however often it is asked, and a person's provider wins over the stage's.

use sea_orm::{ConnectionTrait, EntityTrait};
use ticketry_agent_execution::{launch_run_item, LaunchedRun, RunItemRequest};
use ticketry_entities::agent_run;
use ticketry_runs::RunHostKind;
use ticketry_terminal::TerminalCleanupService;
use ticketry_work_management::{patch_launch_binding, PatchLaunchBinding, PatchValue};

use super::chat_delivery::ChatDelivery;
use super::chat_host_fake::ready_slot;
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
use super::launch_delivery::{count, SettlingCleanupRuntime};

const TASK_TYPE: &str = "00000000000000000000000000089304";
const TODO: &str = "00000000000000000000000000089302";
const CODEX_MODEL: &str = "00000000000000000000000000089371";
const OTHER_TASK: &str = "00000000000000000000000000089310";

/// The delivery store with a Codex agent on the task's stage.
async fn store() -> ChatDelivery {
    let store = ChatDelivery::with(ready_slot()).await;
    ticketry_work_management::install_launch_binding_profile_schema(&store.database)
        .await
        .unwrap();
    ticketry_work_management::install_launch_binding_stage_skills_schema(&store.database)
        .await
        .unwrap();
    patch_launch_binding(
        &store.database,
        PatchLaunchBinding {
            pipeline: PatchValue::Unset,
            issue_type_id: TASK_TYPE.to_owned(),
            state_id: TODO.to_owned(),
            workflow_revision: 0,
            prompt: PatchValue::Value("Implement this ticket.".to_owned()),
            model_id: PatchValue::Value(CODEX_MODEL.to_owned()),
            required_skills: PatchValue::Value(vec![]),
            stage_skills: PatchValue::Value(vec![]),
            profile: PatchValue::Unset,
            reasoning_id: PatchValue::Unset,
            auto_start: PatchValue::Value(false),
            subtree_run_enabled: PatchValue::Value(false),
        },
    )
    .await
    .unwrap();
    store
}

fn chat(identity: &str) -> RunItemRequest {
    RunItemRequest {
        issue_id: CLAIMED_CHILD.to_owned(),
        host: Some(RunHostKind::T3Thread),
        request_identity: Some(identity.to_owned()),
        ..Default::default()
    }
}

async fn run_item(store: &ChatDelivery, request: RunItemRequest) -> Result<LaunchedRun, String> {
    let cleanup = TerminalCleanupService::new(
        store.database.clone(),
        std::sync::Arc::new(SettlingCleanupRuntime),
    );
    launch_run_item(&store.database, &store.launch, &cleanup, request).await
}

async fn decisions(store: &ChatDelivery) -> i64 {
    count(
        &store.database,
        "SELECT COUNT(*) AS count FROM ticketry_launchpolicydecision",
    )
    .await
}

#[tokio::test]
async fn the_same_identity_twice_yields_one_run_and_both_calls_answer_with_it() {
    let store = store().await;

    let first = run_item(&store, chat("ask-1")).await.unwrap();
    let again = run_item(&store, chat("ask-1")).await.unwrap();

    assert_eq!(again, first);
    assert_eq!(first.host, RunHostKind::T3Thread);
    assert_eq!(store.host.started().len(), 1, "one chat started");
    assert_eq!(decisions(&store).await, 1);
    assert!(
        !store.ended(&first.agent_run_id).await,
        "the repeat ends nothing"
    );

    // A late retry, after the run is over, still starts nothing.
    store
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET status = 'completed', ended_at = CURRENT_TIMESTAMP \
             WHERE id = '{}'",
            first.agent_run_id
        ))
        .await
        .unwrap();
    assert_eq!(
        run_item(&store, chat("ask-1")).await.unwrap().agent_run_id,
        first.agent_run_id
    );
    assert_eq!(store.host.started().len(), 1);

    // Another name is another run.
    let other = run_item(&store, chat("ask-2")).await.unwrap();
    assert_ne!(other.agent_run_id, first.agent_run_id);
    assert_eq!(store.host.started().len(), 2);
}

#[tokio::test]
async fn a_repeat_of_a_launch_that_failed_is_refused_and_another_name_starts() {
    let store = store().await;
    let failed = run_item(&store, chat("ask-1")).await.unwrap();
    store
        .database
        .execute_unprepared(&format!(
            "UPDATE runs_launch_effects SET state = 'failed', applied_at = NULL, lease_owner = NULL, lease_expires_at = NULL WHERE agent_run_id = '{}'",
            failed.agent_run_id
        ))
        .await
        .unwrap();

    assert_eq!(
        run_item(&store, chat("ask-1")).await,
        Err("chat_launch_rejected".to_owned())
    );
    assert_eq!(store.host.started().len(), 1);

    let next = run_item(&store, chat("ask-2")).await.unwrap();
    assert_ne!(next.agent_run_id, failed.agent_run_id);
    assert_eq!(store.host.started().len(), 2);
}

#[tokio::test]
async fn two_calls_at_once_with_one_identity_share_one_run() {
    let store = store().await;

    let (left, right) = tokio::join!(
        run_item(&store, chat("ask-1")),
        run_item(&store, chat("ask-1"))
    );

    assert_eq!(left.unwrap().agent_run_id, right.unwrap().agent_run_id);
    assert_eq!(store.host.started().len(), 1);
}

#[tokio::test]
async fn an_identity_never_answers_for_a_different_ask() {
    let store = store().await;
    run_item(&store, chat("ask-1")).await.unwrap();

    for changed in [
        RunItemRequest {
            issue_id: OTHER_TASK.to_owned(),
            ..chat("ask-1")
        },
        RunItemRequest {
            provider: Some("claude".to_owned()),
            ..chat("ask-1")
        },
        RunItemRequest {
            host: Some(RunHostKind::Terminal),
            ..chat("ask-1")
        },
    ] {
        assert_eq!(
            run_item(&store, changed).await,
            Err("request_identity_conflict".to_owned())
        );
    }
    assert_eq!(
        run_item(&store, chat(" ")).await,
        Err("request_identity_invalid".to_owned())
    );
    assert_eq!(store.host.started().len(), 1);
}

#[tokio::test]
async fn a_chosen_provider_replaces_the_stages_agent() {
    let store = store().await;

    let configured = run_item(&store, chat("ask-1")).await.unwrap();
    let chosen = run_item(
        &store,
        RunItemRequest {
            provider: Some("claude".to_owned()),
            ..chat("ask-2")
        },
    )
    .await
    .unwrap();

    assert_eq!(configured.provider.as_deref(), Some("codex"));
    assert_eq!(chosen.provider.as_deref(), Some("claude"));
    let started = store.host.started();
    assert_eq!(started[0].model.as_deref(), Some("slice6-model"));
    assert_eq!(started[1].provider, "claude");
    assert_eq!(
        started[1].model, None,
        "the stage's Codex model is not Claude's"
    );
    let run = agent_run::Entity::find_by_id(&chosen.agent_run_id)
        .one(&store.database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(run.agent.as_deref(), Some("claude"));
}

#[tokio::test]
async fn without_an_identity_every_call_is_a_new_run() {
    let store = store().await;
    let unnamed = || RunItemRequest {
        request_identity: None,
        ..chat("")
    };

    let first = run_item(&store, unnamed()).await.unwrap();
    let second = run_item(&store, unnamed()).await.unwrap();

    assert_ne!(first.agent_run_id, second.agent_run_id);
    assert_eq!(store.host.started().len(), 2);
}
