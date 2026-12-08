//! Run Now's chat host check: a Run Now whose run would go to a chat host
//! that cannot take it is refused while the Story still sits in Ideas.

use std::sync::atomic::Ordering;

use sea_orm::{ConnectionTrait, EntityTrait, PaginatorTrait};
use ticketry_entities::launch_policy_decision;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::RunHostKind;

use super::chat_host_fake::{down_slot, ready_slot};
use super::run_now_fixture::{fixture_with_chat_host, human, state_id, Fixture, IDEAS, IMPLEMENT};

async fn default_host(fixture: &Fixture, host: &str) {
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

async fn decisions(fixture: &Fixture) -> u64 {
    launch_policy_decision::Entity::find()
        .count(&fixture.database)
        .await
        .unwrap()
}

#[tokio::test]
async fn run_now_on_a_chat_host_that_cannot_take_it_refuses_before_moving() {
    // Chosen Chat, and the stored default with no choice: both refused.
    for (choice, stored) in [(Some(RunHostKind::T3Thread), "terminal"), (None, "t3_thread")] {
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
    let mut request = human("meml-9");
    request.host = Some(RunHostKind::T3Thread);

    fixture.service.execute(request).await.unwrap();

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
async fn a_chat_refusal_after_the_move_is_the_committed_late_failure_with_its_code() {
    let fixture = fixture_with_chat_host(Some("chat_host_unavailable"), ChatHostSlot::new()).await;

    let refusal = fixture.service.execute(human("meml-9")).await.unwrap_err();

    assert_eq!(refusal.code, "chat_host_unavailable");
    assert_eq!(
        refusal.committed_state.map(|state| state.id.replace('-', "")),
        Some(IMPLEMENT.to_owned())
    );
}
