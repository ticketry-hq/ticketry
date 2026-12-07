use sea_orm::ConnectionTrait;

use super::*;
use crate::command_journal::CommandJournal;
use crate::test_chat_fake::ChatFixture;

async fn steps_of(fixture: &ChatFixture, run: &str) -> LaunchSteps {
    CommandJournal::launch_steps(&fixture.database, run)
        .await
        .unwrap()
        .unwrap()
}

async fn fence(fixture: &ChatFixture, steps: &LaunchSteps, effect: &str) -> Fence {
    pass_fence(
        &fixture.host.runs,
        &fixture.database,
        steps,
        effect,
        "launch-owner",
        chat_lease_seconds(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn the_fence_holds_renews_and_sees_a_lost_lease_and_an_end() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-fence").await.unwrap();
    let effect = &prepared.effect.effect_id;
    let run = &prepared.effect.agent_run_id;
    fixture.claim(&prepared).await;
    let steps = steps_of(&fixture, run).await;
    assert_eq!(fence(&fixture, &steps, effect).await, Fence::Held);
    fixture.expire_leases().await;
    assert_eq!(fence(&fixture, &steps, effect).await, Fence::Lost);

    let prepared = fixture.prepare_ticket("req-fence-2").await.unwrap();
    fixture.claim(&prepared).await;
    let run = &prepared.effect.agent_run_id;
    let steps = steps_of(&fixture, run).await;
    ticketry_runs::end_chat_run(
        &fixture.database,
        run,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        fence(&fixture, &steps, &prepared.effect.effect_id).await,
        Fence::RunEnded
    );
}

#[tokio::test]
async fn a_rejected_launch_row_reads_as_the_run_ended() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-reject").await.unwrap();
    fixture.claim(&prepared).await;
    let steps = steps_of(&fixture, &prepared.effect.agent_run_id).await;
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_thread_commands SET state = 'rejected' WHERE command_id = '{}'",
            steps.first_message.command_id
        ))
        .await
        .unwrap();
    assert_eq!(
        fence(&fixture, &steps, &prepared.effect.effect_id).await,
        Fence::RunEnded
    );
}

#[test]
fn the_lease_is_the_readiness_timeout_plus_a_margin() {
    assert_eq!(chat_lease_seconds(), 240);
}
