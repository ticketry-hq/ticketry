use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use super::*;

const LIMIT: Duration = Duration::from_secs(10);

/// Records each launch and answers every request with a named thread.
const APP_SERVER: &str = r#"#!/bin/sh
home=$(dirname "$0")
echo $$ >> "$home/launches"
id=0
while IFS= read -r request; do
  id=$(printf '%s' "$request" | sed 's/.*"id":\([0-9]*\).*/\1/')
  printf '{"id":%s,"result":{"thread":{"name":"Named"}}}\n' "$id"
done
"#;

struct AppServer(tempfile::TempDir);

impl AppServer {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let server = Self(home);
        std::fs::write(server.executable(), APP_SERVER).unwrap();
        std::fs::set_permissions(server.executable(), std::fs::Permissions::from_mode(0o700))
            .unwrap();
        server
    }

    fn executable(&self) -> PathBuf {
        self.0.path().join("codex")
    }

    fn launches(&self) -> usize {
        std::fs::read_to_string(self.0.path().join("launches"))
            .unwrap_or_default()
            .lines()
            .count()
    }
}

async fn rests(client: &CodexAppServerClient) {
    let resting = async {
        while !client.resident.lock().await.resting {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LIMIT, resting)
        .await
        .expect("the unused child rests");
    assert!(client.resident.lock().await.connection.is_none());
}

#[tokio::test]
async fn an_unused_child_rests_and_the_next_read_starts_it_without_a_restart_notice() {
    let server = AppServer::new();
    let client = CodexAppServerClient::start_with(&server.executable(), Duration::from_millis(50))
        .await
        .unwrap();
    let mut restarts = client.subscribe_restarts();
    assert_eq!(
        client.read_thread_title("t").await.unwrap().as_deref(),
        Some("Named")
    );
    assert_eq!(server.launches(), 1);

    rests(&client).await;
    assert_eq!(
        client.read_thread_title("t").await.unwrap().as_deref(),
        Some("Named")
    );
    assert_eq!(server.launches(), 2);
    assert!(restarts.try_recv().is_err(), "resting is not a restart");
}

#[tokio::test]
async fn a_child_that_cannot_start_again_goes_through_the_usual_recovery() {
    let server = AppServer::new();
    let client = CodexAppServerClient::start_with(&server.executable(), Duration::from_millis(50))
        .await
        .unwrap();
    rests(&client).await;
    let moved = server.0.path().join("moved");
    std::fs::rename(server.executable(), &moved).unwrap();
    assert!(client.read_thread_title("t").await.is_err());
    std::fs::rename(&moved, server.executable()).unwrap();

    let read = async {
        while client.read_thread_title("t").await.is_err() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(LIMIT, read)
        .await
        .expect("recovers by itself");
}
