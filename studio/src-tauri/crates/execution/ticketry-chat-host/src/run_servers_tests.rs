use std::sync::atomic::Ordering;

use sea_orm::TransactionTrait;
use serde_json::json;

use super::*;
use crate::test_chat_fake::ChatFixture;
use crate::test_store;

async fn connection(fixture: &ChatFixture) -> RpcConnection {
    let endpoint = fixture.host.ready_endpoint().unwrap();
    RpcConnection::open(
        crate::chat_endpoint::ChatEndpoint::origin(&*endpoint),
        &endpoint.bearer_token(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn names_are_refused_until_a_reconcile_and_never_handed_out_twice() {
    let (_directory, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "run-1", "env", None).await;
    test_store::insert_chat_run(&database, "run-2", "env", None).await;
    let names = NamesReconciled::default();
    let transaction = database.begin().await.unwrap();
    let refused = allocate_in(&transaction, "run-1", &names)
        .await
        .unwrap_err();
    assert_eq!(
        refused.code(),
        RunsPersistenceErrorCode::ChatHostUnavailable
    );
    transaction.rollback().await.unwrap();
    assert_eq!(
        test_store::scalar::<i64>(&database, "SELECT COUNT(*) FROM t3_run_servers").await,
        Some(0)
    );
    names.set();
    let mut allocated = Vec::new();
    for run in ["run-1", "run-2"] {
        let transaction = database.begin().await.unwrap();
        allocated.push(allocate_in(&transaction, run, &names).await.unwrap().name);
        transaction.commit().await.unwrap();
    }
    assert_eq!(allocated, ["ticketry-r1", "ticketry-r2"]);
    assert_eq!(
        server_for_run(&database, "run-2").await.unwrap().as_deref(),
        Some("ticketry-r2")
    );
}

#[test]
fn the_registration_is_the_probe_shape_with_the_grant_sensitive() {
    let spec = McpServerSpec {
        command: "/opt/ticketry/ticketry-hook".into(),
        args: vec!["mcp".into(), "--agent-run-id".into(), "run-1".into()],
    };
    assert_eq!(
        registration("ticketry-r3", &spec, "Bearer secret"),
        json!({"patch": {"mcpServers": {"ticketry-r3": {
            "enabled": false,
            "transport": {"type": "stdio", "command": "/opt/ticketry/ticketry-hook",
                          "args": ["mcp", "--agent-run-id", "run-1"],
                          "env": [{"name": "TICKETRY_MCP_AUTHORIZATION",
                                   "value": "Bearer secret", "sensitive": true}]},
        }}}})
    );
    assert_eq!(sequence_of("ticketry-r12"), Some(12));
    assert_eq!(sequence_of("ticketry-r"), None);
    assert_eq!(sequence_of("ticketry-rx"), None);
    assert_eq!(sequence_of("ticketry"), None);
}

#[tokio::test]
async fn a_reconcile_tombstones_names_t3_holds_and_removes_stale_servers() {
    let fixture = ChatFixture::start().await;
    test_store::insert_chat_run(&fixture.database, "live-run", "env-fake", None).await;
    {
        let mut servers = fixture.chat.ticket.servers.lock().unwrap();
        for name in ["ticketry-r5", "ticketry-r9", "other-server"] {
            servers.insert(name.into(), json!({"enabled": false}));
        }
    }
    // r9 belongs to a live run; r5 is unknown to this database.
    fixture
        .database
        .execute_unprepared(
            "INSERT INTO t3_run_servers (seq, agent_run_id, server_name, registered_at)
             VALUES (9, 'live-run', 'ticketry-r9', '2026-12-07T00:00:00Z')",
        )
        .await
        .unwrap();
    let names = NamesReconciled::default();
    let reconciled = reconcile(&connection(&fixture).await, &fixture.database, &names, &[])
        .await
        .unwrap();
    assert!(names.is_set());
    assert_eq!(
        reconciled,
        Reconciled {
            tombstoned: 1,
            removed: 1,
            failed: 0
        }
    );
    let left: Vec<String> = fixture
        .chat
        .ticket
        .servers
        .lock()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(left, ["other-server", "ticketry-r9"]);
    // The next name is past every name T3 ever held.
    test_store::insert_chat_run(&fixture.database, "new-run", "env-fake", None).await;
    let transaction = fixture.database.begin().await.unwrap();
    let next = allocate_in(&transaction, "new-run", &names).await.unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(next.name, "ticketry-r10");
}

#[tokio::test]
async fn a_failed_removal_is_retried_and_never_holds_the_flag_back() {
    let fixture = ChatFixture::start().await;
    fixture
        .chat
        .ticket
        .servers
        .lock()
        .unwrap()
        .insert("ticketry-r4".into(), json!({"enabled": false}));
    fixture
        .chat
        .ticket
        .refuse_remove
        .store(true, Ordering::SeqCst);
    let names = NamesReconciled::default();
    let connection = connection(&fixture).await;
    let first = reconcile(&connection, &fixture.database, &names, &[])
        .await
        .unwrap();
    assert!(names.is_set());
    assert_eq!((first.tombstoned, first.failed), (1, 1));
    fixture
        .chat
        .ticket
        .refuse_remove
        .store(false, Ordering::SeqCst);
    let second = reconcile(&connection, &fixture.database, &names, &[])
        .await
        .unwrap();
    assert_eq!((second.tombstoned, second.removed), (0, 1));
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
}
