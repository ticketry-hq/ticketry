use super::*;
use crate::test_chat_fake::ChatFixture;

#[tokio::test]
async fn preparation_journals_every_id_before_any_send() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    assert!(!prepared.reused);
    let run = &prepared.effect.agent_run_id;
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT t3_environment_id FROM agent_runs WHERE id = '{run}'"
            ))
            .await
            .as_deref(),
        Some("env-fake")
    );
    let command = CommandJournal::launch_command(&fixture.database, run)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(command.thread_id, thread);
    assert_eq!(command.state, "pending");
    assert!(command.command_id.starts_with("ticketry-launch-"));
    assert!(command.message_id.unwrap().starts_with("ticketry-message-"));
    // A crash here leaves every id durable and nothing sent.
    assert_eq!(
        fixture
            .chat
            .launches
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    for (table, column) in [
        ("agent_runs", "id"),
        ("runs_launch_effects", "agent_run_id"),
        ("terminal_launch_material", "agent_run_id"),
    ] {
        assert_eq!(
            fixture
                .text(&format!(
                    "SELECT host FROM {table} WHERE {column} = '{run}'"
                ))
                .await
                .as_deref(),
            Some("t3_thread"),
            "{table}"
        );
    }
}

#[tokio::test]
async fn a_reused_request_mints_nothing_and_keeps_one_thread() {
    let fixture = ChatFixture::start().await;
    let first = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let again = fixture.prepare("req-1", "reply with ok").await.unwrap();
    assert!(again.reused);
    assert_eq!(first.effect.effect_id, again.effect.effect_id);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands")
            .await,
        1
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(DISTINCT t3_thread_id) FROM agent_runs WHERE t3_thread_id IS NOT NULL")
            .await,
        1
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM terminal_launch_material")
            .await,
        1
    );
}

#[tokio::test]
async fn an_empty_prompt_writes_nothing() {
    let fixture = ChatFixture::start().await;
    let error = fixture.prepare("req-1", "  ").await.unwrap_err();
    assert_eq!(error.code(), RunsPersistenceErrorCode::InvalidLaunchIntent);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM agent_runs").await, 0);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands")
            .await,
        0
    );
}

#[test]
fn the_digest_covers_every_launch_input() {
    let inputs = LaunchInputs {
        prompt: "p".into(),
        folder: "/f".into(),
        provider: "claude".into(),
        model: None,
    };
    let mut other = inputs.clone();
    other.model = Some("m".into());
    assert_ne!(inputs.digest(), other.digest());
}
