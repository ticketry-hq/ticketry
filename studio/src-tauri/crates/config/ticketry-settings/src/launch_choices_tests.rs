use serde_json::json;

use super::*;

const TICKET: &str = "11111111-1111-4111-8111-111111111111";
const PARENT: &str = "22222222-2222-4222-8222-222222222222";
const TYPE: &str = "33333333-3333-4333-8333-333333333333";
const STATE: &str = "44444444-4444-4444-8444-444444444444";

fn opus(account: &str) -> serde_json::Value {
    json!({"provider": "claude", "account": {"name": account}, "model": "claude-opus-5-5"})
}

fn lineage() -> Vec<String> {
    vec![TICKET.to_owned(), PARENT.to_owned()]
}

#[test]
fn a_ticket_beats_its_parent_and_a_parent_beats_the_stage() {
    let choices = LaunchChoices::default()
        .with(
            &format!("stage:{TYPE}:{STATE}"),
            json!({"choice": opus("Stage"), "macId": "mini", "host": "t3_thread"}),
        )
        .unwrap()
        .with(
            &format!("ticket:{PARENT}"),
            json!({"choice": opus("Parent")}),
        )
        .unwrap();

    let resolved = choices.resolve(&lineage(), TYPE, STATE);
    assert_eq!(resolved.choice.unwrap().account.unwrap().name, "Parent");
    assert_eq!(
        resolved.mac_id.as_deref(),
        Some("mini"),
        "each field falls through on its own"
    );

    let choices = choices
        .with(&format!("ticket:{TICKET}"), json!({"choice": opus("Own")}))
        .unwrap();
    let resolved = choices.resolve(&lineage(), TYPE, STATE);
    assert_eq!(resolved.choice.unwrap().account.unwrap().name, "Own");
}

#[test]
fn clearing_a_target_removes_it() {
    let target = format!("ticket:{TICKET}");
    let choices = LaunchChoices::default()
        .with(&target, json!({"macId": "mini"}))
        .unwrap();
    assert_eq!(choices.tickets.len(), 1);
    assert!(choices
        .clone()
        .with(&target, json!(null))
        .unwrap()
        .tickets
        .is_empty());
    assert!(choices.with(&target, json!({})).unwrap().tickets.is_empty());
}

#[test]
fn unknown_targets_providers_and_hosts_are_refused() {
    let choices = LaunchChoices::default();
    for (target, value) in [
        ("ticket:nope", json!({"macId": "mini"})),
        ("module:11111111-1111-4111-8111-111111111111", json!(null)),
        ("stage:only-one", json!(null)),
        (
            "ticket:11111111-1111-4111-8111-111111111111",
            json!({"host": "chat"}),
        ),
        (
            "ticket:11111111-1111-4111-8111-111111111111",
            json!({"choice": {"provider": "gemini", "model": "x"}}),
        ),
        ("favorites", json!([{"provider": "claude", "model": ""}])),
    ] {
        assert_eq!(choices.clone().with(target, value), None, "{target}");
    }
}

#[test]
fn an_unreadable_row_means_no_choices() {
    assert_eq!(decode("not json"), LaunchChoices::default());
}
