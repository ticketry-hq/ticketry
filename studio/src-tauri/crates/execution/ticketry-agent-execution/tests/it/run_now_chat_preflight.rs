//! Run Now's chat host check: a Run Now whose run would go to a chat host
//! that cannot take it is refused while the Story still sits in Ideas.

use std::sync::atomic::Ordering;

use sea_orm::{ConnectionTrait, EntityTrait, PaginatorTrait};
use ticketry_entities::launch_policy_decision;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::RunHostKind;

use super::chat_host_fake::{down_slot, ready_slot};
use super::run_now_fixture::{
    fixture_with_chat_host, human, link_module, state_id, Fixture, IDEAS, IMPLEMENT,
};
use super::stage_pipeline_fixture::git;

/// The worktree index a launch resolves its folder through; empty, so the
/// task runs in the module folder.
pub(super) async fn worktree_index(fixture: &Fixture) {
    fixture
        .database
        .execute_unprepared(
            "CREATE TABLE worktrees (
                id text PRIMARY KEY, task_id text NOT NULL, workspace_slug text,
                project_id text, module_id text, ticket_seq integer,
                repo_root text NOT NULL, path text NOT NULL, branch text NOT NULL,
                base_branch text NOT NULL, base_commit text NOT NULL,
                status text NOT NULL, ephemeral bool NOT NULL,
                created_at text NOT NULL, updated_at text NOT NULL,
                pull_request_url varchar
            )",
        )
        .await
        .unwrap();
}

/// Links the fixture module to a fresh Git checkout on `main` (D-33).
async fn module_checkout(fixture: &Fixture) -> tempfile::TempDir {
    worktree_index(fixture).await;
    let folder = tempfile::tempdir().unwrap();
    git(folder.path(), &["init", "-q", "-b", "main"]);
    git(
        folder.path(),
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.test",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "base",
        ],
    );
    link_module(&fixture.database, &folder.path().display().to_string()).await;
    folder
}

pub(super) async fn default_host(fixture: &Fixture, host: &str) {
    fixture
        .database
        .execute_unprepared(&format!(
            "INSERT INTO app_settings (scope, \"key\", value, updated_at) VALUES \
             ('host', 'instant_launch', \
              '{{\"initial_prompt\":\"\",\"auto_close\":false,\"default_host\":\"{host}\"}}', \
              CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
}

pub(super) async fn decisions(fixture: &Fixture) -> u64 {
    launch_policy_decision::Entity::find()
        .count(&fixture.database)
        .await
        .unwrap()
}

#[tokio::test]
async fn run_now_on_a_chat_host_that_cannot_take_it_refuses_before_moving() {
    // Chosen Chat, and the stored default with no choice: both refused.
    for (choice, stored) in [
        (Some(RunHostKind::T3Thread), "terminal"),
        (None, "t3_thread"),
    ] {
        let (slot, host) = down_slot();
        let fixture = fixture_with_chat_host(None, slot).await;
        default_host(&fixture, stored).await;
        let mut request = human("meml-9");
        request.host = choice;

        let refusal = fixture.service.execute(request).await.unwrap_err();

        assert_eq!(refusal.code, "chat_host_unavailable", "{choice:?}/{stored}");
        assert!(refusal.committed_state.is_none(), "nothing committed");
        assert_eq!(state_id(&fixture.database).await.as_deref(), Some(IDEAS));
        assert_eq!(decisions(&fixture).await, 0, "no decision recorded");
        assert_eq!(fixture.launches.load(Ordering::SeqCst), 0);
        assert!(host.started().is_empty());
    }
}

#[tokio::test]
async fn run_now_with_no_chat_host_installed_ignores_a_chat_default() {
    let fixture = fixture_with_chat_host(None, ChatHostSlot::new()).await;
    default_host(&fixture, "t3_thread").await;

    let success = fixture.service.execute(human("meml-9")).await.unwrap();

    assert_eq!(success.committed_state.id.replace('-', ""), IMPLEMENT);
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn run_now_chosen_chat_on_a_ready_host_records_the_host_and_launches() {
    let (slot, _host) = ready_slot();
    let fixture = fixture_with_chat_host(None, slot).await;
    let _checkout = module_checkout(&fixture).await;
    let mut request = human("meml-9");
    request.host = Some(RunHostKind::T3Thread);

    fixture
        .service
        .execute(request)
        .await
        .map_err(|refusal| format!("{}: {}", refusal.code, refusal.detail))
        .unwrap();

    let decision = launch_policy_decision::Entity::find()
        .one(&fixture.database)
        .await
        .unwrap()
        .unwrap();
    assert!(
        decision.decision_json.contains("\"host\":\"t3_thread\""),
        "a replay launches on the same host: {}",
        decision.decision_json
    );
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn run_now_replay_keeps_its_explicit_environment_and_refuses_a_changed_choice() {
    let (slot, host) = ready_slot();
    *host.environment.lock().unwrap() = Some("workstation-chat".into());
    let fixture = fixture_with_chat_host(None, slot).await;
    let _checkout = module_checkout(&fixture).await;
    let mut request = human("meml-9");
    request.host = Some(RunHostKind::T3Thread);
    request.chat_environment_id = Some("workstation-chat".into());

    let original = fixture.service.execute(request.clone()).await.unwrap();
    let decision = launch_policy_decision::Entity::find()
        .one(&fixture.database)
        .await
        .unwrap()
        .unwrap();
    let recorded: serde_json::Value = serde_json::from_str(&decision.decision_json).unwrap();
    assert_eq!(recorded["chat_environment_id"], "workstation-chat");

    *host.environment.lock().unwrap() = Some("other-chat".into());
    let replay = fixture.service.execute(request.clone()).await.unwrap();
    assert_eq!(replay.run.agent_run_id, original.run.agent_run_id);
    request.chat_environment_id = Some("other-chat".into());
    let refusal = fixture.service.execute(request).await.unwrap_err();
    assert_eq!(refusal.code, "request_identity_conflict");
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
    assert_eq!(decisions(&fixture).await, 1);
}

#[tokio::test]
async fn a_chat_refusal_after_the_move_is_the_committed_late_failure_with_its_code() {
    let fixture = fixture_with_chat_host(Some("chat_host_unavailable"), ChatHostSlot::new()).await;

    let refusal = fixture.service.execute(human("meml-9")).await.unwrap_err();

    assert_eq!(refusal.code, "chat_host_unavailable");
    assert_eq!(
        refusal
            .committed_state
            .map(|state| state.id.replace('-', "")),
        Some(IMPLEMENT.to_owned())
    );
}

/// D-33: a chat run on a module folder that is not a Git checkout on a
/// branch is refused while the Story still sits in Ideas.
#[tokio::test]
async fn run_now_chat_on_a_folder_that_is_not_a_checkout_refuses_before_moving() {
    let (slot, host) = ready_slot();
    let fixture = fixture_with_chat_host(None, slot).await;
    worktree_index(&fixture).await;
    let mut request = human("meml-9");
    request.host = Some(RunHostKind::T3Thread);

    let refusal = fixture.service.execute(request).await.unwrap_err();

    assert_eq!(
        refusal.code, "chat_folder_not_a_checkout",
        "{}",
        refusal.detail
    );
    assert!(refusal.committed_state.is_none(), "nothing committed");
    assert_eq!(state_id(&fixture.database).await.as_deref(), Some(IDEAS));
    assert_eq!(decisions(&fixture).await, 0, "no decision recorded");
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 0);
    assert!(host.started().is_empty());
}
