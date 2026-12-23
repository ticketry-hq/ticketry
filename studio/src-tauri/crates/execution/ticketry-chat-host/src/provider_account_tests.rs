//! Which T3 account a launch picks, and both launch paths using it.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use ticketry_launch::RunHostError;

use super::*;
use crate::test_chat_fake::ChatFixture;

/// The default Claude account is off and two others are on, in this order.
fn two_accounts() -> Value {
    json!({"providerInstances": {
        "antigravity": {"driver": "antigravity", "enabled": true},
        "claudeAgent_2": {"driver": "claudeAgent", "enabled": true},
        "claudeAgent_eds": {"driver": "claudeAgent", "enabled": true},
        "claudeAgent": {"driver": "claudeAgent", "enabled": false},
        "codex": {"driver": "codex"},
    }})
}

fn all_claude_off() -> Value {
    json!({"providerInstances": {
        "claudeAgent": {"driver": "claudeAgent", "enabled": false},
        "claudeAgent_2": {"driver": "claudeAgent", "enabled": false},
    }})
}

fn claude(settings: &Value, project: Option<&str>) -> Option<String> {
    enabled_account(settings, project, ProviderInstance::ClaudeAgent)
}

#[test]
fn the_default_account_is_used_whenever_it_is_on() {
    assert_eq!(claude(&json!({}), None).as_deref(), Some("claudeAgent"));
    let mut settings = two_accounts();
    settings["providerInstances"]["claudeAgent"]["enabled"] = json!(true);
    assert_eq!(claude(&settings, None).as_deref(), Some("claudeAgent"));
    assert_eq!(
        enabled_account(&two_accounts(), None, ProviderInstance::Codex).as_deref(),
        Some("codex")
    );
}

#[test]
fn a_default_that_is_off_gives_way_to_the_first_enabled_account_in_settings_order() {
    let mut settings = two_accounts();
    assert_eq!(claude(&settings, None).as_deref(), Some("claudeAgent_2"));
    settings["providerInstances"]["claudeAgent_2"] =
        json!({"driver": "claudeAgent", "config": {"enabled": false}});
    assert_eq!(claude(&settings, None).as_deref(), Some("claudeAgent_eds"));
    assert_eq!(claude(&all_claude_off(), None), None);
}

#[test]
fn a_projects_own_switch_wins_over_the_accounts() {
    let mut settings = two_accounts();
    settings["projectSettingsOverrides"] = json!({
        "p-on": {"providerInstances": {"claudeAgent": {"enabled": true}}},
        "p-off": {"providerInstances": {"claudeAgent_2": {"enabled": false}}},
    });
    for (project, expected) in [
        ("p-on", "claudeAgent"),
        ("p-off", "claudeAgent_eds"),
        ("p-other", "claudeAgent_2"),
    ] {
        assert_eq!(claude(&settings, Some(project)).as_deref(), Some(expected));
    }
}

#[test]
fn a_chosen_account_is_found_by_id_then_by_name_and_never_swapped() {
    let mut settings = two_accounts();
    settings["providerInstances"]["claudeAgent_2"]["displayName"] = json!("Team");
    let pick = |id: &str, name: &str| {
        let chosen = LaunchAccount {
            id: Some(id.to_owned()),
            name: name.to_owned(),
        };
        chosen_account(&settings, None, ProviderInstance::ClaudeAgent, &chosen)
    };
    assert_eq!(
        pick("claudeAgent_eds", "EDS").as_deref(),
        Some("claudeAgent_eds")
    );
    assert_eq!(
        pick("claudeAgent_team", " team ").as_deref(),
        Some("claudeAgent_2")
    );
    assert_eq!(pick("claudeAgent", "Claude"), None, "it is turned off");
    assert_eq!(pick("codex", "Codex"), None, "another provider's account");
}

fn sent_instance(fixture: &ChatFixture) -> Value {
    fixture
        .server
        .requests()
        .iter()
        .find_map(|(_, payload)| payload.get("modelSelection").cloned())
        .expect("a thread was asked for")["instanceId"]
        .clone()
}

#[tokio::test]
async fn an_instant_chat_starts_on_the_enabled_account() {
    let fixture = ChatFixture::start().await;
    *fixture.chat.ticket.providers.lock().unwrap() = two_accounts();
    let prepared = fixture.prepare("req-account", "Hello").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    assert_eq!(sent_instance(&fixture), "claudeAgent_2");
}

#[tokio::test]
async fn a_ticket_chat_starts_on_the_enabled_account() {
    let fixture = ChatFixture::start_ticketed().await;
    *fixture.chat.ticket.providers.lock().unwrap() = two_accounts();
    let prepared = fixture.prepare_ticket("req-account").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    assert_eq!(sent_instance(&fixture), "claudeAgent_2");
}

#[tokio::test]
async fn a_ticket_chat_keeps_its_chosen_account_or_is_refused() {
    let choose = |fixture: &ChatFixture, prepared: &_, id: &str| {
        let mut start = fixture.ticket_start(prepared);
        start.ticket.as_mut().unwrap().account = Some(LaunchAccount {
            id: Some(id.to_owned()),
            name: id.to_owned(),
        });
        start
    };
    let fixture = ChatFixture::start_ticketed().await;
    *fixture.chat.ticket.providers.lock().unwrap() = two_accounts();
    let prepared = fixture.prepare_ticket("req-chosen").await.unwrap();
    fixture.claim(&prepared).await;
    let start = choose(&fixture, &prepared, "claudeAgent_eds");
    ticketry_launch::RunHost::start(&*fixture.host, start)
        .await
        .unwrap();
    assert_eq!(sent_instance(&fixture), "claudeAgent_eds");

    let fixture = ChatFixture::start_ticketed().await;
    *fixture.chat.ticket.providers.lock().unwrap() = two_accounts();
    let prepared = fixture.prepare_ticket("req-missing").await.unwrap();
    fixture.claim(&prepared).await;
    let start = choose(&fixture, &prepared, "claudeAgent");
    let refused = ticketry_launch::RunHost::start(&*fixture.host, start)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, RunHostError::Rejected { .. }),
        "{refused:?}"
    );
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn with_every_account_off_nothing_is_sent_and_the_refusal_says_what_to_do() {
    let instant = ChatFixture::start().await;
    *instant.chat.ticket.providers.lock().unwrap() = all_claude_off();
    let prepared = instant.prepare("req-off", "Hello").await.unwrap();
    let refused = instant.launch(&prepared).await.unwrap_err();
    assert!(
        matches!(&refused, RunHostError::Rejected { message }
            if message.starts_with("Every Claude account is turned off in T3 Code")),
        "{refused:?}"
    );
    assert_eq!(instant.chat.launches.load(Ordering::SeqCst), 0);
    assert_eq!(instant.effect_state(&prepared).await, "failed");

    let ticketed = ChatFixture::start_ticketed().await;
    *ticketed.chat.ticket.providers.lock().unwrap() = all_claude_off();
    let prepared = ticketed.prepare_ticket("req-off").await.unwrap();
    let refused = ticketed.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(refused, RunHostError::Rejected { .. }));
    assert_eq!(ticketed.chat.ticket.registers.load(Ordering::SeqCst), 0);
    assert_eq!(ticketed.chat.ticket.creates.load(Ordering::SeqCst), 0);
    assert_eq!(ticketed.effect_state(&prepared).await, "failed");
}
