use super::*;

fn dispatch(fake: &ChatFake, kind: &str, id: &str, details: Value) -> ChatAnswer {
    let mut payload = json!({"type": kind, "commandId": id, "threadId": "thread"});
    payload
        .as_object_mut()
        .unwrap()
        .extend(details.as_object().unwrap().clone());
    fake.answer(DISPATCH_COMMAND, &payload).unwrap()
}

fn receive(answer: ChatAnswer) -> Value {
    let ChatAnswer::Reply(reply) = answer else {
        panic!("expected a successful dispatch");
    };
    reply
}

fn refuse(answer: ChatAnswer, expected: &str) {
    let ChatAnswer::DispatchRefusal(detail) = answer else {
        panic!("expected a structured dispatch refusal");
    };
    assert_eq!(detail, expected);
}

fn with_idle_thread() -> ChatFake {
    let fake = ChatFake::default();
    receive(dispatch(&fake, "thread.create", "create", json!({})));
    fake
}

async fn snapshot(response: axum::response::Response) -> Value {
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test]
async fn settlement_is_immediately_visible_and_duplicate_commands_reuse_the_receipt() {
    let fake = with_idle_thread();
    let active = receive(dispatch(
        &fake,
        "thread.unsettle",
        "unsettle",
        json!({"reason": "user"}),
    ));
    let read = snapshot(fake.thread("thread")).await;
    assert_eq!(read["snapshotSequence"], active["sequence"]);
    assert_eq!(read["projection"]["thread"]["settledOverride"], "active");
    assert!(read["projection"]["thread"]["unsettledAt"].is_string());

    fake.settlement.drop_reply.store(true, Ordering::SeqCst);
    assert!(matches!(
        dispatch(&fake, "thread.settle", "settle", json!({})),
        ChatAnswer::Drop
    ));
    let read = snapshot(fake.thread("thread")).await;
    let thread = &read["projection"]["thread"];
    assert_eq!(thread["settledOverride"], "settled");
    assert!(thread["settledAt"].is_string());
    assert!(thread["unsettledAt"].is_null());
    assert!(thread["archivedAt"].is_null());

    let replay = receive(dispatch(&fake, "thread.settle", "settle", json!({})));
    assert_eq!(replay["sequence"], read["snapshotSequence"]);
    assert_eq!(snapshot(fake.thread("thread")).await, read);
    let shell = snapshot(fake.shell()).await;
    assert_eq!(shell["threads"][0]["settledAt"], thread["settledAt"]);
    assert_eq!(shell["threads"][0]["settledOverride"], "settled");
}

#[test]
fn a_message_reopens_a_settled_thread_and_held_messages_and_stale_runs_prevent_settlement() {
    let fake = with_idle_thread();
    fake.apply_external_settlement("thread", true);
    receive(dispatch(
        &fake,
        "thread.metadata.update",
        "rename",
        json!({"title": "renamed"}),
    ));
    assert_eq!(
        fake.threads.lock().unwrap()["thread"]["thread"]["settledOverride"],
        "settled"
    );
    receive(dispatch(
        &fake,
        "message.dispatch",
        "message",
        json!({"messageId": "user-1"}),
    ));
    let thread = fake.threads.lock().unwrap()["thread"]["thread"].clone();
    assert!(thread["settledOverride"].is_null());
    assert!(thread["settledAt"].is_null());
    assert!(thread["unsettledAt"].is_string());
    refuse(
        dispatch(&fake, "thread.settle", "running", json!({})),
        "Thread thread is still running. Stop it before settling.",
    );

    receive(dispatch(
        &fake,
        "message.dispatch",
        "queued",
        json!({"messageId": "user-2"}),
    ));
    let first = "run:thread:thread:ordinal:1";
    receive(dispatch(
        &fake,
        "run.interrupt",
        "hold",
        json!({"runId": first, "holdQueue": true}),
    ));
    assert_eq!(
        fake.threads.lock().unwrap()["thread"]["runs"][1]["queueHeld"],
        true
    );
    refuse(
        dispatch(&fake, "thread.settle", "held", json!({})),
        "Thread thread has a queued message. Send it or remove it from the queue before settling.",
    );
    refuse(
        dispatch(
            &fake,
            "thread.settle",
            "stale",
            json!({"expectedLatestRunId": first}),
        ),
        "The thread received another run before settlement.",
    );
    fake.complete_turn("thread");
    receive(dispatch(
        &fake,
        "thread.auto-settle",
        "auto",
        json!({"snapshotAt": now()}),
    ));
    refuse(
        dispatch(&fake, "run.interrupt", "interrupt", json!({"runId": first})),
        "Run run:thread:thread:ordinal:1 is not interruptible.",
    );
    assert_eq!(
        fake.threads.lock().unwrap()["thread"]["thread"]["settledOverride"],
        "settled"
    );
}

#[test]
fn archived_threads_refuse_settlement_and_unsettlement() {
    let fake = with_idle_thread();
    fake.edit_thread("thread", |projection| {
        projection["thread"]["archivedAt"] = json!(now());
    });
    for kind in ["thread.settle", "thread.unsettle"] {
        refuse(
            dispatch(&fake, kind, kind, json!({})),
            "Thread thread is archived.",
        );
    }
}

#[test]
fn a_pending_approval_refusal_is_remembered_after_the_thread_goes_idle() {
    let fake = with_idle_thread();
    receive(dispatch(
        &fake,
        "message.dispatch",
        "message",
        json!({"messageId": "user-1"}),
    ));
    fake.edit_thread("thread", |projection| {
        projection["runtimeRequests"] = json!([{
            "id": "approval", "kind": "command", "status": "pending",
            "responseCapability": {"type": "live"},
        }]);
    });
    let detail = "Thread thread is waiting on an approval or question. Answer it before settling.";
    refuse(
        dispatch(&fake, "thread.settle", "approval-settle", json!({})),
        detail,
    );

    fake.edit_thread("thread", |projection| {
        projection["runtimeRequests"][0]["status"] = json!("resolved");
    });
    fake.complete_turn("thread");
    let replay = dispatch(&fake, "thread.settle", "approval-settle", json!({}));
    let ChatAnswer::PreviouslyRejected(replay_detail) = replay else {
        panic!("expected a previously rejected dispatch");
    };
    assert_eq!(
        replay_detail,
        format!("Command approval-settle was previously rejected: {detail}")
    );
    receive(dispatch(&fake, "thread.settle", "fresh-settle", json!({})));
}
