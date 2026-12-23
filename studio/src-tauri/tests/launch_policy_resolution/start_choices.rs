//! What a person picks in the start box, or saves on a ticket or a stage,
//! decides the launch; an automatic start that cannot have it waits.

use std::sync::{Arc, Mutex};

use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_settings::{LaunchAccount, LaunchChoice};
use ticketry_work_management::{
    prepare_pending_auto_starts, rejections_for_work_item, CallerScope, LaunchPick,
    LaunchPolicyDecision, LaunchPolicyRequest, NotStartedOnMac, PickUnavailable, PickedLaunchSlot,
    PickedLaunches, StartedOnMac,
};

use super::{fixture, request, MODULE, STATE, TASK, TYPE};

const MINI: &str = "mac-mini";

fn opus() -> LaunchChoice {
    LaunchChoice {
        provider: "claude".into(),
        account: Some(LaunchAccount {
            id: Some("claudeAgent_2".into()),
            name: "Team".into(),
        }),
        model: "claude-opus-5-5".into(),
        reasoning: Some("xhigh".into()),
    }
}

async fn save(database: &DatabaseConnection, choices: serde_json::Value) {
    database
        .execute_unprepared(&format!(
            "INSERT OR REPLACE INTO app_settings VALUES
                ('host', 'launch_choices', '{choices}', CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
}

async fn move_ticket(database: &DatabaseConnection, id: &str) {
    database
        .execute_unprepared(&super::chat_agent::occurrence(id, 1))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_picked_model_keeps_its_account_and_effort_and_skips_the_catalogue() {
    let (_directory, _database, resolver) = fixture().await;
    let decision = resolver
        .resolve(LaunchPolicyRequest {
            pick: LaunchPick {
                choice: Some(opus()),
                note: Some("  Start with the tests.  ".into()),
                ..Default::default()
            },
            ..request(CallerScope::Interactive, "picked")
        })
        .await
        .unwrap();
    assert!(decision.picked);
    assert_eq!(decision.provider, "claude");
    assert_eq!(decision.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(decision.reasoning.as_deref(), Some("xhigh"));
    assert_eq!(decision.account, opus().account);
    assert_eq!(decision.note.as_deref(), Some("Start with the tests."));
    assert_eq!(decision.prompt, "Implement it.");
}

#[tokio::test]
async fn just_chat_leaves_out_the_stage_instructions_and_skills() {
    let (_directory, _database, resolver) = fixture().await;
    let decision = resolver
        .resolve(LaunchPolicyRequest {
            pick: LaunchPick {
                just_chat: true,
                ..Default::default()
            },
            ..request(CallerScope::Interactive, "chat")
        })
        .await
        .unwrap();
    assert_eq!(decision.prompt, "");
    assert!(decision.stage_skills.is_empty() && decision.required_skills.is_empty());
    assert!(!decision.picked);
}

#[tokio::test]
async fn just_chat_works_in_a_stage_with_no_launch_binding() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared("DELETE FROM worktracker_launchbinding")
        .await
        .unwrap();
    let plain = resolver
        .resolve(request(CallerScope::Interactive, "plain"))
        .await
        .unwrap_err();
    assert_eq!(plain.code(), "binding_not_configured");
    let chat = resolver
        .resolve(LaunchPolicyRequest {
            pick: LaunchPick {
                choice: Some(opus()),
                just_chat: true,
                ..Default::default()
            },
            ..request(CallerScope::Interactive, "chat-unbound")
        })
        .await
        .unwrap();
    assert_eq!(chat.prompt, "");
    assert_eq!(chat.model.as_deref(), Some("claude-opus-5-5"));
}

#[tokio::test]
async fn a_parents_choice_beats_the_stages_and_each_field_falls_through_alone() {
    let (_directory, database, resolver) = fixture().await;
    save(
        &database,
        serde_json::json!({
            "tickets": { MODULE: { "choice": opus() } },
            "stages": { format!("{TYPE}:{STATE}"): {
                "choice": { "provider": "codex", "model": "gpt-6.3-astra" }, "host": "t3_thread"
            } }
        }),
    )
    .await;
    let decision = resolver
        .resolve(request(CallerScope::Interactive, "saved"))
        .await
        .unwrap();
    assert_eq!(decision.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(decision.host.as_deref(), Some("t3_thread"));
}

#[tokio::test]
async fn antigravity_runs_in_chat_only() {
    let (_directory, _database, resolver) = fixture().await;
    let pick = LaunchPick {
        choice: Some(LaunchChoice {
            provider: "agy".into(),
            account: None,
            model: "gemini-4-neon".into(),
            reasoning: None,
        }),
        ..Default::default()
    };
    let chat = resolver
        .resolve(LaunchPolicyRequest {
            pick: pick.clone(),
            ..request(CallerScope::Interactive, "neon")
        })
        .await
        .unwrap();
    assert_eq!(chat.host.as_deref(), Some("t3_thread"));
    let refused = resolver
        .resolve(LaunchPolicyRequest {
            pick,
            host: Some("terminal".into()),
            ..request(CallerScope::Interactive, "neon-terminal")
        })
        .await
        .unwrap_err();
    assert_eq!(refused.code(), "antigravity_chat_only");
}

#[derive(Default)]
struct Mini(Mutex<Option<PickUnavailable>>);

#[async_trait::async_trait]
impl PickedLaunches for Mini {
    async fn check(&self, decision: &LaunchPolicyDecision) -> Result<(), PickUnavailable> {
        assert!(decision.picked || decision.run_on_mac.is_some());
        self.0.lock().unwrap().clone().map_or(Ok(()), Err)
    }

    async fn start_on_mac(
        &self,
        _decision: &LaunchPolicyDecision,
    ) -> Result<StartedOnMac, NotStartedOnMac> {
        unreachable!("preparing a decision never starts it")
    }
}

#[tokio::test]
async fn an_automatic_start_waits_for_its_mac_and_says_why() {
    let (_directory, database, resolver) = fixture().await;
    let mini = Arc::new(Mini(Mutex::new(Some(PickUnavailable::Mac(
        "Waiting for the mini.".into(),
    )))));
    let slot = PickedLaunchSlot::default();
    slot.install(mini.clone());
    let resolver = resolver.with_picked_launches(slot);
    save(
        &database,
        serde_json::json!({ "tickets": { TASK: { "macId": MINI } } }),
    )
    .await;
    move_ticket(&database, "20202020202020202020202020202020").await;

    let waiting = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert!(waiting.is_empty());
    let rejections = rejections_for_work_item(&database, TASK).await.unwrap();
    assert_eq!(rejections[0].code, "launch_mac_unavailable");
    assert_eq!(rejections[0].message, "Waiting for the mini.");
    assert!(rejections[0].recoverable);

    mini.0.lock().unwrap().take();
    database
        .execute_unprepared(
            "UPDATE ticketry_launchpolicyrejection SET rejected_at = '2020-01-01 00:00:00'",
        )
        .await
        .unwrap();
    let started = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].run_on_mac.as_deref(), Some(MINI));
}

#[tokio::test]
async fn nothing_else_runs_a_ticket_set_to_another_mac_here() {
    let (_directory, database, resolver) = fixture().await;
    save(
        &database,
        serde_json::json!({ "tickets": { TASK: { "macId": MINI } } }),
    )
    .await;
    for scope in [
        CallerScope::Interactive,
        CallerScope::RunNow,
        CallerScope::Subtree,
    ] {
        let refused = resolver
            .resolve(request(scope, scope.as_str()))
            .await
            .unwrap_err();
        assert_eq!(refused.code(), "launch_set_to_other_mac");
    }
    // The start box chose this Mac for this run.
    let here = resolver
        .resolve(LaunchPolicyRequest {
            pick: LaunchPick {
                here: true,
                ..Default::default()
            },
            ..request(CallerScope::Interactive, "here")
        })
        .await
        .unwrap();
    assert_eq!(here.run_on_mac, None);
}
