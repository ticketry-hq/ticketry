use serde_json::json;

use super::fake_mac::{FakeMac, TOKEN};
use super::{code_and_reason, Phone, TEST_LIMITS};
use crate::link_failure::LinkFailureCode::{
    CodeRefused, NeedsUpdate, Refused, Removed, Unreachable,
};
use crate::phone_session::PhoneSession;

#[tokio::test]
async fn pairing_checks_the_mac_first_and_the_sign_in_survives_a_restart() {
    let mac = FakeMac::start().await;
    let phone = Phone::new();
    assert_eq!(phone.session.paired(), None);

    let shown = phone
        .session
        .pair(&format!("{}/", mac.address), "ABCD-EFGH", "My phone")
        .await
        .unwrap();
    assert_eq!(shown.address, mac.address);
    assert_eq!(
        (shown.mac_id.as_str(), shown.mac_name.as_str()),
        ("mac-1", "Desk Mac")
    );
    assert_eq!(
        mac.calls(),
        ["GET /phone-link/hello", "POST /phone-link/pair"]
    );
    let pair = &mac.heard()[1];
    assert_eq!(
        pair.body,
        json!({ "code": "ABCD-EFGH", "deviceName": "My phone" })
    );
    assert_eq!(pair.authorization, None);

    let restarted = PhoneSession::open(phone.data.path(), TEST_LIMITS);
    assert_eq!(restarted.paired(), Some(shown));
    restarted.execute("{}".into()).await.unwrap();
    let signed = format!("Bearer {TOKEN}");
    assert_eq!(
        mac.heard()[2].authorization.as_deref(),
        Some(signed.as_str())
    );
    for heard in mac.heard() {
        assert_eq!(heard.protocol.as_deref(), Some("3"), "{}", heard.call);
    }

    restarted.forget().unwrap();
    assert_eq!(
        PhoneSession::open(phone.data.path(), TEST_LIMITS).paired(),
        None
    );
}

#[tokio::test]
async fn the_code_is_never_sent_to_something_that_is_not_our_phone_link() {
    let mac = FakeMac::start().await;
    let phone = Phone::new();
    for (answer, expected) in [
        (
            json!({ "service": "other", "protocol": 3 }),
            (Refused, Some("not_a_phone_link".into())),
        ),
        (
            json!({ "service": "ticketry-phone-link", "protocol": 2 }),
            (NeedsUpdate, None),
        ),
    ] {
        mac.answers(200, answer);
        let failure = phone
            .session
            .pair(&mac.address, "ABCD-EFGH", "My phone")
            .await;
        assert_eq!(code_and_reason(failure.unwrap_err()), expected);
    }
    assert_eq!(mac.calls(), ["GET /phone-link/hello"; 2]);
    assert_eq!(phone.session.paired(), None);
}

#[tokio::test]
async fn graphql_text_passes_through_untouched() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let answer = "{ \"data\":  {\"name\":\"\u{e9}\"} }";
    mac.answers(200, answer);
    let request = r#"{"query":"query Now { now }","operationName":"Now"}"#;
    assert_eq!(phone.session.execute(request.into()).await.unwrap(), answer);
    let heard = mac.heard().pop().unwrap();
    assert_eq!(heard.call, "POST /phone-link/graphql");
    assert_eq!(heard.body["operationName"], "Now");
}

#[tokio::test]
async fn every_refusal_reaches_the_page_as_its_own_kind() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let body = |code: &str| json!({ "code": code, "message": "Invented reason." }).to_string();
    for (status, body, expected) in [
        (401, body("removed"), (Removed, None)),
        (426, body("needs_update"), (NeedsUpdate, None)),
        (403, body("code_refused"), (CodeRefused, None)),
        (
            404,
            body("run_not_found"),
            (Refused, Some("run_not_found".to_owned())),
        ),
        (
            409,
            body("request_closed"),
            (Refused, Some("request_closed".to_owned())),
        ),
        (
            503,
            body("chat_host_unavailable"),
            (Refused, Some("chat_host_unavailable".to_owned())),
        ),
        // Tailscale Serve, with the Mac up and Ticketry closed.
        (502, String::new(), (Unreachable, None)),
        (
            500,
            "<html>".to_owned(),
            (Refused, Some("unexpected_answer".to_owned())),
        ),
        (
            200,
            "<html>".to_owned(),
            (Refused, Some("unexpected_answer".to_owned())),
        ),
    ] {
        mac.answers(status, body);
        let failure = phone
            .session
            .call("GET", "/runs/run-1/conversation", None)
            .await;
        assert_eq!(code_and_reason(failure.unwrap_err()), expected, "{status}");
    }
}

#[tokio::test]
async fn a_refused_code_leaves_the_phone_unpaired() {
    let mac = FakeMac::start().await;
    let phone = Phone::new();
    mac.answers(
        403,
        json!({ "code": "code_refused", "message": "Ask for a new code." }),
    );
    let failure = phone
        .session
        .pair(&mac.address, "AAAA-AAAA", "My phone")
        .await
        .unwrap_err();
    assert_eq!(
        (failure.code, failure.message.as_str()),
        (CodeRefused, "Ask for a new code.")
    );
    assert_eq!(phone.session.paired(), None);
}

#[tokio::test]
async fn a_mac_that_is_off_or_stays_silent_is_unreachable() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    mac.never_answers();
    let silent = phone.session.execute("{}".into()).await.unwrap_err();
    assert_eq!(code_and_reason(silent), (Unreachable, None));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let off = phone
        .session
        .pair(&closed, "ABCD-EFGH", "My phone")
        .await
        .unwrap_err();
    assert_eq!(code_and_reason(off), (Unreachable, None));
    // A failed pairing must not lose the Mac we already have.
    assert_eq!(phone.session.paired().unwrap().address, mac.address);
}

#[tokio::test]
async fn an_unpaired_phone_sends_nothing() {
    let phone = Phone::new();
    let failure = phone.session.execute("{}".into()).await.unwrap_err();
    assert_eq!(code_and_reason(failure), (Removed, None));
}

#[tokio::test]
async fn the_page_can_call_run_and_worktree_routes_and_nothing_else() {
    let mac = FakeMac::start().await;
    let phone = Phone::paired(&mac).await;
    let reply = json!({ "requestId": "r-1", "text": "Yes" });
    phone
        .session
        .call("POST", "/runs/run-1/reply", Some(&reply))
        .await
        .unwrap();
    assert_eq!(mac.heard().pop().unwrap().body, reply);
    let read = phone
        .session
        .call("GET", "/runs/run-1/conversation?after=3", None)
        .await
        .unwrap();
    assert_eq!(
        read,
        json!({ "answered": "GET /phone-link/runs/run-1/conversation?after=3" })
    );
    let trusted = phone
        .session
        .call("POST", "/worktrees/ticket-1/trust", Some(&json!({})))
        .await
        .unwrap();
    assert_eq!(
        trusted,
        json!({ "answered": "POST /phone-link/worktrees/ticket-1/trust" })
    );

    let calls = mac.calls().len();
    for (method, path) in [
        ("POST", "/graphql"),
        ("POST", "/worktrees/"),
        ("POST", "/worktrees/../pair"),
        ("POST", "/pair"),
        ("GET", "/runs/"),
        ("GET", "/runs/../hello"),
        ("GET", "/runs/%2e%2e/hello"),
        ("GET", "/runs/..\\hello"),
        ("GET", "runs/run-1/conversation"),
        ("GET", "@example.com/runs/run-1"),
        ("DELETE", "/runs/run-1"),
    ] {
        let failure = phone.session.call(method, path, None).await.unwrap_err();
        assert_eq!(
            code_and_reason(failure),
            (Refused, Some("call_not_allowed".into())),
            "{path}"
        );
    }
    assert_eq!(mac.calls().len(), calls);
}
