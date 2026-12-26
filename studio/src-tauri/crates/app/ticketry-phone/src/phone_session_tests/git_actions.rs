use std::time::Duration;

use serde_json::json;

use super::fake_mac::FakeMac;
use super::{code_and_reason, Phone};
use crate::link_failure::LinkFailureCode::Unreachable;

const SLOWER_THAN_AN_ORDINARY_CALL: Duration = Duration::from_millis(1_200);

fn request(operation: &str) -> String {
    json!({
        "query": format!("mutation {operation} {{ done }}"),
        "operationName": operation,
        "variables": { "note": "WorktreeMerge" },
    })
    .to_string()
}

#[tokio::test]
async fn a_git_action_is_waited_for_longer_than_any_other_call() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    mac.answers_after(SLOWER_THAN_AN_ORDINARY_CALL);

    for action in [
        "WorktreeCommit",
        "WorktreeCreatePullRequest",
        "ModuleCheckoutPush",
    ] {
        assert!(
            phone.session.execute(request(action)).await.is_ok(),
            "{action}"
        );
    }
    // Reads of the same checkout, other writes, and a request with no name.
    for other in ["WorktreeChanges", "WorktreeMergePreview", "UpdateWorkItem"] {
        let failure = phone.session.execute(request(other)).await.unwrap_err();
        assert_eq!(code_and_reason(failure), (Unreachable, None), "{other}");
    }
    let unnamed = phone.session.execute("{}".into()).await.unwrap_err();
    assert_eq!(code_and_reason(unnamed), (Unreachable, None));
    let run = phone.session.call("GET", "/runs/run-1/conversation", None);
    assert_eq!(code_and_reason(run.await.unwrap_err()), (Unreachable, None));
}

#[tokio::test]
async fn a_git_action_without_an_answer_is_given_up_in_the_end() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    mac.never_answers();
    let failure = phone.session.execute(request("WorktreePush")).await;
    assert_eq!(code_and_reason(failure.unwrap_err()), (Unreachable, None));
}
