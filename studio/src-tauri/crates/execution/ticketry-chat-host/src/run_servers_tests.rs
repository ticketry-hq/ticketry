use std::sync::atomic::Ordering;

use sea_orm::TransactionTrait;
use serde_json::json;

use super::*;
use crate::host_access::HostAccess;
use crate::launch_service::ChatRunHost;
use crate::shell_snapshot::ShellThread;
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
    let built_in = RunServerNames::BuiltIn;
    assert_eq!(built_in.sequence_of("ticketry-r12"), Some(12));
    assert_eq!(built_in.sequence_of("ticketry-r"), None);
    assert_eq!(built_in.sequence_of("ticketry-rx"), None);
    assert_eq!(built_in.sequence_of("ticketry"), None);
}

#[tokio::test]
async fn a_reconcile_tombstones_names_t3_holds_and_removes_stale_servers() {
    let fixture = ChatFixture::start().await;
    test_store::insert_chat_run(&fixture.database, "live-run", "env-fake", None).await;
    test_store::insert_chat_run(&fixture.database, "prepared-run", "env-fake", None).await;
    {
        let mut servers = fixture.chat.ticket.servers.lock().unwrap();
        for name in ["ticketry-r5", "ticketry-r8", "ticketry-r9", "other-server"] {
            servers.insert(name.into(), json!({"enabled": false}));
        }
    }
    // r8 belongs to a prepared Move, r9 to a live run, and r5 is unknown.
    fixture
        .database
        .execute_unprepared(
            "UPDATE agent_runs
             SET scope = 'board_move_pending', status = 'board_move_prepared',
                 ended_at = '2026-12-07T00:00:00Z'
             WHERE id = 'prepared-run';
             INSERT INTO t3_run_servers (seq, agent_run_id, server_name, registered_at)
             VALUES (9, 'live-run', 'ticketry-r9', '2026-12-07T00:00:00Z'),
                    (8, 'prepared-run', 'ticketry-r8', '2026-12-07T00:00:00Z')",
        )
        .await
        .unwrap();
    let names = NamesReconciled::default();
    let reconciled = reconcile(
        &connection(&fixture).await,
        &fixture.database,
        &names,
        &[],
        None,
    )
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
    assert_eq!(left, ["other-server", "ticketry-r8", "ticketry-r9"]);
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
    let first = reconcile(&connection, &fixture.database, &names, &[], None)
        .await
        .unwrap();
    assert!(names.is_set());
    assert_eq!((first.tombstoned, first.failed), (1, 1));
    fixture
        .chat
        .ticket
        .refuse_remove
        .store(false, Ordering::SeqCst);
    let second = reconcile(&connection, &fixture.database, &names, &[], None)
        .await
        .unwrap();
    assert_eq!((second.tombstoned, second.removed), (0, 1));
    assert!(fixture.chat.ticket.servers.lock().unwrap().is_empty());
}

fn tagged(tag: &str) -> RunServerNames {
    RunServerNames::Attached {
        tag: tag.to_owned(),
    }
}

fn thread_naming(id: &str, servers: &[&str]) -> ShellThread {
    ShellThread {
        id: id.to_owned(),
        project_id: None,
        enabled_servers: Vec::new(),
        named_servers: servers.iter().map(|name| (*name).to_owned()).collect(),
        archived: false,
    }
}

async fn record_server(database: &sea_orm::DatabaseConnection, seq: i64, run: &str, name: &str) {
    database
        .execute_raw(statement(
            "INSERT INTO t3_run_servers (seq, agent_run_id, server_name, registered_at)
             VALUES (?, ?, ?, '2026-12-09T00:00:00Z')",
            vec![seq.into(), run.into(), name.into()],
        ))
        .await
        .unwrap();
}

/// [overhaul-942] Two installs on one T3 server. Each reconcile tombstones and
/// removes only its own tag's names, and allocates past only its own; the
/// other install's live entry keeps its exact value.
#[tokio::test]
async fn overhaul_942_two_install_tags_on_one_server_leave_each_other_alone() {
    let fixture = ChatFixture::start().await;
    let first = &fixture.database;
    let (_store, second) = test_store::open().await;
    test_store::insert_chat_run(first, "a-live", "env-fake", None).await;
    record_server(first, 5, "a-live", "tkaaaar5").await;
    test_store::insert_chat_run(&second, "b-live", "env-fake", None).await;
    record_server(&second, 3, "b-live", "tkbbbbr3").await;
    let b_entry = json!({"enabled": false, "transport": {"type": "stdio", "command": "b"}});
    {
        let mut servers = fixture.chat.ticket.servers.lock().unwrap();
        servers.insert("tkaaaar5".into(), json!({"enabled": false}));
        servers.insert("tkaaaar6".into(), json!({"enabled": false}));
        servers.insert("tkbbbbr3".into(), b_entry.clone());
        servers.insert("tkbbbbr7".into(), json!({"enabled": false}));
        servers.insert("ticketry-r4".into(), json!({"enabled": false}));
        servers.insert("other-server".into(), json!({"enabled": false}));
    }
    let threads = [
        thread_naming("t-a", &["tkaaaar9"]),
        thread_naming("t-b", &["tkbbbbr8", "ticketry-r2"]),
    ];
    let connection = connection(&fixture).await;

    let a_names = NamesReconciled::new(tagged("aaaa"));
    let a_threads = thread_names(&threads, a_names.scheme());
    assert_eq!(a_threads, ["tkaaaar9"]);
    let a = reconcile(&connection, first, &a_names, &a_threads, None)
        .await
        .unwrap();
    assert_eq!(
        a,
        Reconciled {
            tombstoned: 2,
            removed: 1,
            failed: 0
        }
    );
    let left = |fixture: &ChatFixture| -> Vec<String> {
        let mut names: Vec<String> = fixture
            .chat
            .ticket
            .servers
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        left(&fixture),
        [
            "other-server",
            "ticketry-r4",
            "tkaaaar5",
            "tkbbbbr3",
            "tkbbbbr7"
        ]
    );

    let b_names = NamesReconciled::new(tagged("bbbb"));
    let b_threads = thread_names(&threads, b_names.scheme());
    assert_eq!(b_threads, ["tkbbbbr8"]);
    let b = reconcile(&connection, &second, &b_names, &b_threads, None)
        .await
        .unwrap();
    assert_eq!((b.tombstoned, b.removed, b.failed), (2, 1, 0));
    assert_eq!(
        left(&fixture),
        ["other-server", "ticketry-r4", "tkaaaar5", "tkbbbbr3"]
    );
    assert_eq!(
        fixture.chat.ticket.servers.lock().unwrap()["tkbbbbr3"],
        b_entry,
        "the other install's live entry is not overwritten"
    );
    for (database, other) in [(first, "tkbbbb%"), (&second, "tkaaaa%")] {
        let count = test_store::scalar::<i64>(
            database,
            &format!("SELECT COUNT(*) FROM t3_run_servers WHERE server_name LIKE '{other}' OR server_name LIKE 'ticketry-r%'"),
        )
        .await;
        assert_eq!(count, Some(0), "no tombstone of another scheme's name");
    }

    // Each allocates past only its own names, in its own scheme.
    test_store::insert_chat_run(first, "a-new", "env-fake", None).await;
    let transaction = first.begin().await.unwrap();
    let next = allocate_in(&transaction, "a-new", &a_names).await.unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(next.name, "tkaaaar10");
    test_store::insert_chat_run(&second, "b-new", "env-fake", None).await;
    let transaction = second.begin().await.unwrap();
    let next = allocate_in(&transaction, "b-new", &b_names).await.unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(next.name, "tkbbbbr9");
}

/// The scheme comes from the HostAccess variant: a host built over an
/// attached access names its runs with that tag.
#[tokio::test]
async fn the_host_takes_its_naming_scheme_from_its_access() {
    let fixture = ChatFixture::start().await;
    assert_eq!(fixture.host.names.scheme(), &RunServerNames::BuiltIn);
    fixture.fixed.lock().unwrap().names = tagged("3fa2");
    let host = ChatRunHost::with_access(
        HostAccess::Fixed(fixture.fixed.clone()),
        fixture.database.clone(),
        None,
    );
    assert_eq!(host.names.scheme(), &tagged("3fa2"));
    host.names.set();
    test_store::insert_chat_run(&fixture.database, "run-1", "env-fake", None).await;
    let transaction = fixture.database.begin().await.unwrap();
    let server = allocate_in(&transaction, "run-1", &host.names)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(server.name, "tk3fa2r1");
}
