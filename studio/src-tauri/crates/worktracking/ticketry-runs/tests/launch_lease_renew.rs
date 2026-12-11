//! A launch lease is renewed only by its owner, and only while it is live.

#[path = "../../../../tests/common/runs_status_fixture.rs"]
mod fixture;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_runs::{
    LaunchIntent, PrepareLaunchRequest, RunHostKind, RunSnapshot, RunsServices, MAX_LEASE_SECONDS,
};

async fn claimed(database: &DatabaseConnection) -> RunsServices {
    let services = RunsServices::new(database.clone());
    services
        .effects()
        .prepare_launch(PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: "effect-renew".into(),
                agent_run_id: "run-renew".into(),
                automation_attempt_id: None,
                request_id: "request-renew".into(),
                project_id: fixture::PROJECT.into(),
                issue_id: fixture::TASK.into(),
                scope: "task".into(),
                provider: Some("claude".into()),
                target_kind: "task".into(),
                target_id: fixture::TASK.into(),
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot::default(),
        })
        .await
        .unwrap();
    services
        .effects()
        .claim("effect-renew", "me", 60)
        .await
        .unwrap();
    services
}

async fn expiry(database: &DatabaseConnection) -> String {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT lease_expires_at FROM runs_launch_effects".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "lease_expires_at")
        .unwrap()
}

mod launch_claim {
    use super::*;

    #[tokio::test]
    async fn the_owner_extends_a_live_lease() {
        let (_directory, database) = fixture::open().await;
        let services = claimed(&database).await;
        let before = expiry(&database).await;
        let renewed = services
            .effects()
            .renew("effect-renew", "me", 600)
            .await
            .unwrap();
        assert_eq!(renewed.lease_owner, "me");
        assert!(expiry(&database).await > before);
        assert_eq!(renewed.lease_expires_at, expiry(&database).await);
    }

    #[tokio::test]
    async fn another_owner_or_an_expired_lease_is_not_held_and_changes_nothing() {
        let (_directory, database) = fixture::open().await;
        let services = claimed(&database).await;
        let before = expiry(&database).await;
        let stolen = services
            .effects()
            .renew("effect-renew", "thief", 600)
            .await
            .unwrap_err();
        assert_eq!(stolen.code_str(), "launch_lease_not_held");
        assert_eq!(expiry(&database).await, before);

        database
            .execute_unprepared(
                "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'",
            )
            .await
            .unwrap();
        let revived = services
            .effects()
            .renew("effect-renew", "me", 600)
            .await
            .unwrap_err();
        assert_eq!(revived.code_str(), "launch_lease_not_held");
        assert_eq!(expiry(&database).await, "2000-01-01 00:00:00");
    }

    #[tokio::test]
    async fn a_renewal_is_bounded_like_a_claim() {
        let (_directory, database) = fixture::open().await;
        let services = claimed(&database).await;
        for seconds in [0, MAX_LEASE_SECONDS + 1] {
            let refused = services
                .effects()
                .renew("effect-renew", "me", seconds)
                .await
                .unwrap_err();
            assert_eq!(refused.code_str(), "launch_intent_invalid");
        }
    }
}
