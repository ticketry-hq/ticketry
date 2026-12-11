use std::time::Duration;

use sea_orm::TransactionTrait;
use ticketry_runs::{PrepareLaunchRequest, RunSnapshot, RunsServices};

use crate::test_chat_fake::with_material;
use crate::test_store::{MODULE, PROJECT};

use crate::attached_server_record::{AttachedConnection, AttachedServerRecord, write_record};
use crate::secret::BearerToken;
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_support::{FakeServer, FakeT3};
use crate::{AttachedHost, AttachedHostConfig, ChatHostStatus, ChatHostSupervisor};

use super::*;

#[tokio::test]
async fn built_in_and_attached_hosts_route_by_persisted_environment() {
    let (data, database) = crate::test_store::open().await;
    let built_server = FakeServer::start().await;
    let fake = FakeT3::new();
    let built = ChatHostSupervisor::start(
        fake.config(built_server.port())
            .with_run_store(database.clone()),
    );

    let attached_server = FakeServer::start().await;
    attached_server.state.auth.set_environment_id("mine");
    let now = chrono::Utc::now();
    write_record(
        data.path(),
        &AttachedServerRecord {
            connection: AttachedConnection {
                origin: attached_server.origin(),
                environment_id: "mine".into(),
                server_version: "0.1.14".into(),
                protocol: crate::pin::T3_PIN.protocol,
                scopes: Vec::new(),
                expires_at: now + chrono::Duration::days(30),
                connected_at: now,
            },
            bearer: BearerToken::new(ROOT_BEARER.into()),
        },
    )
    .unwrap();
    let attached = AttachedHost::start_for(
        AttachedHostConfig::new(data.path().to_owned(), Some(database.clone()), 1..=0),
        "mine".to_owned(),
    );
    for mut status in [built.subscribe_status(), attached.subscribe_status()] {
        tokio::time::timeout(
            Duration::from_secs(5),
            status.wait_for(|status| *status == ChatHostStatus::Ready),
        )
        .await
        .unwrap()
        .unwrap();
    }

    let built_environment = built.endpoint().unwrap().environment_id().to_owned();
    assert_ne!(built_environment, "mine");
    crate::test_store::insert_chat_run(
        &database,
        "built-run",
        &built_environment,
        Some("thread-built"),
    )
    .await;
    crate::test_store::insert_chat_run(&database, "attached-run", "mine", Some("thread-attached"))
        .await;

    let router = EnvironmentRouter::new(database.clone());
    router.install_built_in(ChatRunHost::new(built.clone(), database.clone(), None));
    let attached_run_host = ChatRunHost::attached(attached.clone(), database.clone(), None);
    assert!(router.install_attached("mine".into(), now, attached_run_host.clone(),));
    assert!(!router.install_attached(built_environment.clone(), now, attached_run_host.clone(),));
    router.set_default(ServerMode::Attached, Some("mine".into()));
    assert!(router.accepts_environment(Some(&built_environment), false));
    assert!(router.accepts_environment(Some("mine"), false));
    assert!(!router.accepts_environment(Some("missing"), false));
    for (run, environment) in [
        ("built-run", built_environment.as_str()),
        ("attached-run", "mine"),
    ] {
        let endpoint = router.endpoint_for_run(run).await.unwrap();
        assert_eq!(endpoint.environment_id(), environment);
        assert_eq!(router.standing(run).await.unwrap(), RunStanding::Live);
    }

    let mut intent = LaunchIntent {
        chat_environment_id: Some(built_environment.clone()),
        agent_run_id: uuid::Uuid::new_v4().simple().to_string(),
        effect_id: uuid::Uuid::new_v4().simple().to_string(),
        automation_attempt_id: None,
        request_id: "explicit-nondefault".into(),
        project_id: PROJECT.into(),
        issue_id: MODULE.into(),
        scope: "instant".into(),
        provider: Some("claude".into()),
        target_kind: "module".into(),
        target_id: MODULE.into(),
        policy_reference: None,
        host: RunHostKind::T3Thread,
    };
    let request = PrepareLaunchRequest {
        intent: intent.clone(),
        snapshot: RunSnapshot {
            cwd: Some(data.path().to_string_lossy().into_owned()),
            initial_prompt: Some("Test the exact nondefault route".into()),
            ..RunSnapshot::default()
        },
    };
    RunsServices::new(database.clone())
        .effects()
        .prepare_launch_with(
            request,
            &with_material(&*router, "Test the exact nondefault route", "instant"),
        )
        .await
        .unwrap();
    assert_eq!(
        router
            .endpoint_for_run(&intent.agent_run_id)
            .await
            .unwrap()
            .environment_id(),
        built_environment
    );
    let transaction = database.begin().await.unwrap();
    router
        .prepare_in(&transaction, &intent, true)
        .await
        .unwrap();
    intent.chat_environment_id = Some("mine".into());
    assert_eq!(
        router
            .prepare_in(&transaction, &intent, true)
            .await
            .unwrap_err()
            .code(),
        RunsPersistenceErrorCode::InvalidLaunchIntent
    );
    transaction.rollback().await.unwrap();

    for id in ["built-run", "attached-run"] {
        crate::test_store::record_applied_chat_launch(&database, id).await;
    }
    let pass = crate::watcher::Watcher::new(attached_run_host.clone())
        .reconcile_once()
        .await;
    assert_eq!(
        pass.polled, 1,
        "one watcher polls only its environment's settled runs"
    );
    assert!(
        attached_server
            .seen()
            .iter()
            .any(|(path, authorized)| *authorized && path.ends_with("/thread-attached"))
    );
    assert!(
        !attached_server
            .seen()
            .iter()
            .any(|(path, _)| path.ends_with("/thread-built"))
    );
    assert_eq!(
        router.standing("built-run").await.unwrap(),
        RunStanding::Live
    );

    let transaction = database.begin().await.unwrap();
    ticketry_runs::record_chat_cleanup_in(&transaction, "attached-run")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    router.end_and_confirm("attached-run").await.unwrap();
    assert!(
        built_server
            .seen()
            .iter()
            .all(|(path, _)| !path.ends_with("/thread-attached"))
    );

    attached.shutdown().await;
    assert!(router.is_ready(), "the built-in device is still ready");
    assert!(
        !router.accepts_environment(None, false),
        "the selected default is offline"
    );
    assert_eq!(
        router.standing("attached-run").await.unwrap(),
        RunStanding::Unknown
    );
    assert!(matches!(
        router.end_and_confirm("attached-run").await,
        Err(RunHostError::Unavailable)
    ));
    assert_eq!(
        router
            .endpoint_for_run("built-run")
            .await
            .unwrap()
            .environment_id(),
        built_environment
    );
    built.shutdown().await;
}
