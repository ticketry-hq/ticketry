//! A Conversation's name is the title its T3 thread got after the launch.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use ticketry_launch::{RunHost, RunHostError};

use crate::environment_router::EnvironmentRouter;
use crate::test_chat_fake::ChatFixture;

/// Launches a Conversation of `provider`; answers its run and T3 thread.
async fn launched(fixture: &ChatFixture, provider: &str) -> (String, String) {
    let prepared = fixture
        .prepare_for(provider, provider, "why is the sky blue", "instant", None)
        .await
        .unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    (run, thread)
}

/// T3 has made the title, or failed to when there is none.
fn title_made(fixture: &ChatFixture, thread: &str, title: Option<&str>) {
    fixture.chat.edit_thread(thread, |projection| {
        if let Some(title) = title {
            projection["thread"]["title"] = json!(title);
        }
        projection["thread"]["titleRegeneration"] = Value::Null;
    });
}

#[tokio::test]
async fn a_codex_conversation_is_named_by_the_title_t3_makes() {
    let fixture = Arc::new(ChatFixture::start().await);
    let (run, thread) = launched(&fixture, "codex").await;
    // Nothing Codex itself could be asked by.
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND provider_session_id IS NULL"
            ))
            .await,
        1
    );
    // The first turn may be over before the title is there.
    let naming = tokio::spawn({
        let fixture = fixture.clone();
        let thread = thread.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            title_made(&fixture, &thread, Some(" Colour of the sky "));
        }
    });
    assert_eq!(
        fixture.host.chat_name(&run).await,
        Ok(Some("Colour of the sky".to_owned()))
    );
    naming.await.unwrap();
}

#[tokio::test]
async fn the_title_ticketry_launched_with_is_no_name() {
    let fixture = ChatFixture::start().await;
    let (codex, thread) = launched(&fixture, "codex").await;
    title_made(&fixture, &thread, None);
    assert_eq!(fixture.host.chat_name(&codex).await, Ok(None));

    // T3 is asked for a title only where one is shown.
    let (claude, thread) = launched(&fixture, "claude").await;
    let titles = |thread: &str| {
        fixture.chat.threads.lock().unwrap()[thread]["thread"]["titleRegeneration"].clone()
    };
    assert_eq!(titles(&thread), Value::Null);
    assert_eq!(fixture.host.chat_name(&claude).await, Ok(None));
}

#[tokio::test]
async fn the_name_is_read_from_the_runs_own_environment() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "codex").await;
    title_made(&fixture, &thread, Some("Colour of the sky"));
    let router = EnvironmentRouter::new(fixture.database.clone());
    assert_eq!(router.chat_name(&run).await, Err(RunHostError::Unavailable));
    router.install_built_in(fixture.host.clone());
    assert_eq!(
        router.chat_name(&run).await,
        Ok(Some("Colour of the sky".to_owned()))
    );

    fixture
        .chat
        .unreadable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(router.chat_name(&run).await, Err(RunHostError::Unavailable));
}
