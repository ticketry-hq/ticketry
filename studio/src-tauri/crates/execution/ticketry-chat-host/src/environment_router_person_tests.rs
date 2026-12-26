//! The router sends a person's read, reply and answer to the environment the
//! run was launched in.

use serde_json::json;
use ticketry_launch::PermissionDecision;

use super::*;
use crate::test_chat_fake::ChatFixture;

#[tokio::test]
async fn a_persons_calls_reach_the_runs_own_environment() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = fixture.run_showing("codex-approval-before.json").await;
    let request = fixture.chat.threads.lock().unwrap()[&thread]["runtimeRequests"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let router = EnvironmentRouter::new(fixture.database.clone());
    let accept = || PersonAnswer::Decision(PermissionDecision::Accept);
    assert_eq!(
        router.conversation(&run, None).await,
        Err(RunHostError::Unavailable),
        "no host serves its environment"
    );
    router.install_built_in(fixture.host.clone());

    let ConversationRead::Changed(chat) = router.conversation(&run, None).await.unwrap() else {
        panic!("a first read answers");
    };
    assert_eq!(chat.request.unwrap().id, request);
    assert_eq!(
        router.conversation(&run, Some(chat.sequence)).await,
        Ok(ConversationRead::Unchanged)
    );
    assert_eq!(
        router.reply(&run, "use tabs", "key-1").await,
        Ok(Delivery::Sent)
    );
    assert_eq!(
        router.answer(&run, &request, accept(), "key-2").await,
        Ok(())
    );
    assert_eq!(
        fixture.chat.requests.applied.lock().unwrap()[0]["decision"],
        json!("accept")
    );

    crate::test_store::insert_chat_run(&fixture.database, "elsewhere", "env-other", Some("t"))
        .await;
    assert_eq!(
        router.conversation("elsewhere", None).await,
        Err(RunHostError::Unavailable)
    );
    assert_eq!(
        router.reply("elsewhere", "hi", "key-3").await,
        Err(RunHostError::Unavailable)
    );
    assert_eq!(
        router
            .answer("elsewhere", &request, accept(), "key-4")
            .await,
        Err(RunHostError::Unavailable)
    );
    assert_eq!(
        router.conversation("no-such-run", None).await,
        Err(RunHostError::Unsupported)
    );
}
