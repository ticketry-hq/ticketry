use serde_json::{json, Value};

use super::*;

fn requests(values: Value) -> Vec<RuntimeRequest> {
    serde_json::from_value(values).unwrap()
}

fn at(second: u32) -> String {
    format!("2026-12-07T10:00:{second:02}.000Z")
}

fn request(kind: &str, status: &str, opened: u32, closed: Option<u32>) -> Value {
    json!({"id": format!("{kind}-{opened}"), "kind": kind, "status": status,
           "createdAt": at(opened), "resolvedAt": closed.map(at)})
}

fn facts(values: Value) -> Vec<(&'static str, String)> {
    let requests = requests(values);
    request_facts(&requests.iter().collect::<Vec<_>>())
        .into_iter()
        .map(|fact| (fact.kind, fact.at))
        .collect()
}

#[test]
fn every_permission_kind_needs_permission_and_the_rest_need_input() {
    for kind in [
        "command",
        "file-change",
        "file-read",
        "permission",
        "mcp-elicitation",
    ] {
        assert_eq!(
            facts(json!([request(kind, "pending", 1, None)])),
            [("permission_required", at(1))]
        );
    }
    for kind in ["user_input", "something_new"] {
        assert_eq!(
            facts(json!([request(kind, "pending", 1, None)])),
            [("awaiting_input", at(1))]
        );
    }
}

#[test]
fn closing_one_of_several_leaves_the_turn_waiting_for_the_oldest_left() {
    let permission = request("command", "resolved", 1, Some(5));
    let question = request("user_input", "pending", 2, None);
    let open = [permission.clone(), question.clone()];
    assert_eq!(
        facts(json!(open)),
        [
            ("permission_required", at(1)),
            ("permission_required", at(2)),
            ("awaiting_input", at(5)),
        ]
    );
    let answered = request("user_input", "resolved", 2, Some(8));
    assert_eq!(
        facts(json!([permission, answered])).last(),
        Some(&("turn_start", at(8)))
    );
}

#[test]
fn a_lost_last_request_completes_the_turn() {
    for status in ["cancelled", "expired"] {
        let lost = request("command", status, 1, Some(4));
        assert_eq!(
            facts(json!([lost])),
            [("permission_required", at(1)), ("turn_complete", at(4))]
        );
    }
}

/// The lifecycle store drops the second of two facts at one time, so an
/// agent that asks again the moment it is answered must give one fact.
#[test]
fn a_request_opened_as_another_closes_gives_one_fact() {
    let first = request("command", "resolved", 1, Some(4));
    let next = request("user_input", "pending", 4, None);
    assert_eq!(
        facts(json!([first, next])),
        [("permission_required", at(1)), ("awaiting_input", at(4))]
    );
}
