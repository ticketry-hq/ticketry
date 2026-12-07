//! connection_handshake records a run's first authenticated handshake and the
//! bridge's folder once; global and refused handshakes record nothing, and
//! an envelope without `cwd` is still admitted.

use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};

use super::*;

async fn with_handshake_columns(directory: &Path) {
    let database = Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.join("state.db").display()
    ))
    .await
    .unwrap();
    database
        .execute_unprepared(
            "ALTER TABLE agent_runs ADD COLUMN mcp_handshake_at varchar NULL;
             ALTER TABLE agent_runs ADD COLUMN mcp_handshake_cwd text NULL;",
        )
        .await
        .unwrap();
    database.close().await.unwrap();
}

async fn recorded(directory: &Path) -> (Option<String>, Option<String>) {
    let database = Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.join("state.db").display()
    ))
    .await
    .unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT mcp_handshake_at, mcp_handshake_cwd FROM agent_runs WHERE id = 'run-valid'",
        ))
        .await
        .unwrap()
        .unwrap();
    let values = (
        row.try_get("", "mcp_handshake_at").unwrap(),
        row.try_get("", "mcp_handshake_cwd").unwrap(),
    );
    database.close().await.unwrap();
    values
}

fn envelope(authorization: &str, cwd: Option<&str>) -> Value {
    let mut envelope = run_envelope(authorization);
    if let Some(cwd) = cwd {
        envelope["cwd"] = json!(cwd);
    }
    envelope
}

#[tokio::test]
async fn connection_handshake_records_the_first_run_handshake_once() {
    let directory = tempfile::tempdir().unwrap();
    prepare_projects(directory.path()).await;
    with_handshake_columns(directory.path()).await;
    let ownership = own(directory.path());
    let runtime = start(directory.path(), &ownership).await;
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    let socket = runtime.socket_path().to_path_buf();

    // Global and refused handshakes record nothing.
    let (_global, verdict) =
        SocketClient::handshake(&socket, json!({"ticketry_mcp_auth": 1, "mode": "global"})).await;
    assert_eq!(verdict["ok"], true, "{verdict}");
    let (_refused, verdict) =
        SocketClient::handshake(&socket, envelope("Bearer nope", Some("/work/a"))).await;
    assert_eq!(verdict["ok"], false, "{verdict}");
    assert_eq!(recorded(directory.path()).await, (None, None));

    let (_first, verdict) =
        SocketClient::handshake(&socket, envelope(&authorization, Some("/work/a"))).await;
    assert_eq!(verdict["ok"], true, "{verdict}");
    let (first_at, first_cwd) = recorded(directory.path()).await;
    assert!(first_at.is_some());
    assert_eq!(first_cwd.as_deref(), Some("/work/a"));

    let (_second, verdict) =
        SocketClient::handshake(&socket, envelope(&authorization, Some("/work/b"))).await;
    assert_eq!(verdict["ok"], true, "{verdict}");
    assert_eq!(recorded(directory.path()).await, (first_at, first_cwd));
    runtime.shutdown().await;
}

#[tokio::test]
async fn connection_handshake_without_cwd_or_columns_still_admits_the_run() {
    let directory = tempfile::tempdir().unwrap();
    prepare_projects(directory.path()).await;
    let ownership = own(directory.path());
    let runtime = start(directory.path(), &ownership).await;
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    // The fixture store has no handshake columns: the record fails, is
    // logged, and the connection is still admitted.
    let (_client, verdict) =
        SocketClient::handshake(runtime.socket_path(), envelope(&authorization, None)).await;
    assert_eq!(verdict["ok"], true, "{verdict}");
    runtime.shutdown().await;
}
