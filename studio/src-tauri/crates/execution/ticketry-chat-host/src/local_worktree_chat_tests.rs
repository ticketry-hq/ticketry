use std::{path::Path, sync::Arc, time::Duration};

use chrono::Utc;
use serde_json::{json, Value};

use super::*;
use crate::attached_server_record::{write_record, AttachedConnection, AttachedServerRecord};
use crate::secret::BearerToken;
use crate::test_auth_fake::ROOT_BEARER;
use crate::test_chat_fake::ChatFake;
use crate::test_support::FakeServer;
use crate::{AttachedHostConfig, ChatHostStatus};

const THREAD: &str = "thread:delegate%2F1";
const ENVIRONMENT: &str = "env-fake";
const CHECKOUT: &str = "/fixture/chat worktree";

struct Fixture {
    host: Arc<AttachedHost>,
    server: FakeServer,
    chat: Arc<ChatFake>,
    data: tempfile::TempDir,
}

impl Fixture {
    async fn start() -> Self {
        Self::start_for(ENVIRONMENT).await
    }

    async fn start_for(environment: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let server = FakeServer::start().await;
        server.state.auth.set_environment_id(environment);
        let chat = Arc::new(ChatFake::default());
        chat.threads.lock().unwrap().insert(
            THREAD.into(),
            json!({"thread": {"id": THREAD, "title": "Implement adoption", "worktreePath": CHECKOUT}}),
        );
        *server.state.chat.lock().unwrap() = Some(chat.clone());
        save(data.path(), &server.origin(), environment);
        let mut config = AttachedHostConfig::new(data.path().to_owned(), None, 1..=0);
        config.timing.poll_interval = Duration::from_secs(3600);
        let host = AttachedHost::start_for(config, environment.into());
        let mut status = host.subscribe_status();
        tokio::time::timeout(
            Duration::from_secs(5),
            status.wait_for(|status| *status == ChatHostStatus::Ready),
        )
        .await
        .unwrap()
        .unwrap();
        Self {
            host,
            server,
            chat,
            data,
        }
    }

    async fn resolve(&self, reference: &str) -> Result<LocalWorktreeChat, String> {
        resolve_local_worktree_chat([self.host.as_ref()], reference).await
    }

    fn link(&self) -> String {
        format!(
            "http://localhost:{}/threads/{ENVIRONMENT}/thread%3Adelegate%252F1",
            self.server.port()
        )
    }
}

fn save(data: &Path, origin: &str, environment: &str) {
    let now = Utc::now();
    write_record(
        data,
        &AttachedServerRecord {
            connection: AttachedConnection {
                origin: origin.into(),
                environment_id: environment.into(),
                server_version: T3_PIN.version.into(),
                protocol: T3_PIN.protocol,
                scopes: Vec::new(),
                expires_at: now + chrono::Duration::days(1),
                connected_at: now,
            },
            bearer: BearerToken::new(ROOT_BEARER.into()),
        },
    )
    .unwrap();
}

#[tokio::test]
async fn a_link_and_bare_id_read_the_exact_projection_fresh() {
    let fixture = Fixture::start().await;
    let preview = fixture.resolve(&fixture.link()).await.unwrap();
    assert_eq!(preview.title, "Implement adoption");
    assert_eq!(preview.checkout_path, Path::new(CHECKOUT));

    fixture.chat.edit_thread(THREAD, |projection| {
        projection["thread"]["worktreePath"] = json!("/fixture/changed");
    });
    let confirmation = fixture.resolve(THREAD).await.unwrap();
    assert_eq!(confirmation.checkout_path, Path::new("/fixture/changed"));

    let seen = fixture.server.seen();
    let projection_reads: Vec<_> = seen
        .iter()
        .filter(|(path, _)| path.starts_with("/api/orchestration"))
        .collect();
    assert_eq!(projection_reads.len(), 2);
    for (path, authorized) in projection_reads {
        assert_eq!(path, "/api/orchestration/threads/thread:delegate%252F1");
        assert!(authorized);
    }
    fixture.host.shutdown().await;
}

#[tokio::test]
async fn unsafe_references_and_other_attachments_are_never_requested() {
    let fixture = Fixture::start().await;
    let other = FakeServer::start().await;
    for reference in [
        String::new(),
        "..".into(),
        "thread/path".into(),
        "thread\nname".into(),
        fixture.link().replace(ENVIRONMENT, "wrong-environment"),
        fixture
            .link()
            .replace("thread%3Adelegate%252F1", "%2fescape"),
        fixture.link().replace("thread%3Adelegate%252F1", "%2e%2e"),
        fixture.link().replace("localhost", "localhost@127.0.0.1"),
        "t3-thread://v2/wrong-environment/thread".into(),
        "t3-thread://v2/env-fake/unsafe/thread".into(),
        "https://app.t3.codes.evil.invalid/threads/env-fake/thread".into(),
        "https://app.t3.codes/threads/env-fake/thread?host=other".into(),
        format!("{}/env-fake/thread", other.origin()),
        "https://example.invalid/env-fake/thread".into(),
    ] {
        assert!(fixture.resolve(&reference).await.is_err(), "{reference}");
    }
    assert!(other.seen().is_empty());
    assert!(fixture
        .server
        .seen()
        .iter()
        .all(|(path, _)| !path.contains("threads/")));
    fixture.host.shutdown().await;
}

#[tokio::test]
async fn a_link_disambiguates_attachments_without_trying_the_others() {
    let fixture = Fixture::start().await;
    let environment = "env-other";
    let other = Fixture::start_for(environment).await;
    let candidates = [fixture.host.as_ref(), other.host.as_ref()];
    assert!(resolve_local_worktree_chat(candidates, THREAD)
        .await
        .is_err());
    for link in [
        format!(
            "{}/{environment}/thread%3Adelegate%252F1",
            other.server.origin()
        ),
        format!("t3-thread://v2/{environment}/{THREAD}"),
        format!("<t3-thread://v2/{environment}/thread%3Adelegate%252F1>"),
        format!("https://app.t3.codes/threads/{environment}/thread%3Adelegate%252F1#copy-fragment"),
    ] {
        let result = resolve_local_worktree_chat(candidates, &link)
            .await
            .unwrap();
        assert_eq!(result.checkout_path, Path::new(CHECKOUT), "{link}");
    }
    assert!(fixture
        .server
        .seen()
        .iter()
        .all(|(path, _)| !path.contains("threads/")));
    fixture.host.shutdown().await;
    other.host.shutdown().await;
}

#[tokio::test]
async fn a_stale_ready_endpoint_is_checked_again_before_authorization() {
    let fixture = Fixture::start().await;
    let before = fixture.server.seen().len();
    fixture.server.state.auth.set_environment_id("replacement");
    assert!(fixture.resolve(THREAD).await.is_err());
    fixture.server.state.auth.set_environment_id(ENVIRONMENT);
    fixture.server.state.auth.set_protocol(T3_PIN.protocol + 1);
    assert!(fixture.resolve(THREAD).await.is_err());
    let seen = fixture.server.seen();
    assert!(seen.len() >= before + 2);
    assert!(seen[before..]
        .iter()
        .all(|(path, authorized)| { path == "/.well-known/t3/environment" && !authorized }));
    fixture.host.shutdown().await;
}

#[tokio::test]
async fn a_changed_saved_attachment_is_refused_before_using_its_cached_endpoint() {
    let fixture = Fixture::start().await;
    let before = fixture.server.seen().len();
    save(
        fixture.data.path(),
        &format!("http://localhost:{}", fixture.server.port()),
        ENVIRONMENT,
    );
    assert!(fixture.resolve(THREAD).await.is_err());
    assert_eq!(fixture.server.seen().len(), before);
    fixture.host.shutdown().await;
}

#[test]
fn references_have_strict_routes_and_keep_literal_escapes_in_v2_ids() {
    let parsed = ChatReference::parse("t3-thread://v2/env-fake/thread%252F1").unwrap();
    assert_eq!(parsed.thread_id, "thread%252F1");
    assert_eq!(parsed.decoded_fallback.as_deref(), Some("thread%2F1"));
    let parsed = ChatReference::parse("t3-thread://v2/env-fake/thread%2F1").unwrap();
    assert_eq!(parsed.thread_id, "thread%2F1");
    assert!(parsed.decoded_fallback.is_none());
    for invalid in [
        "https:example.invalid",
        "http://127.0.0.1:41773/fake/../env-fake/thread",
        "http://127.0.0.1:41773/env-fake/%2F",
        "http://127.0.0.1:41773/env-fake/%00",
        "https://app.t3.codes/threads/env-fake/thread%bad",
        "t3-thread://v2/env-fake/thread#fragment",
        "t3-thread://v1/thread",
    ] {
        assert!(ChatReference::parse(invalid).is_none(), "{invalid}");
    }
}

#[tokio::test]
async fn missing_paths_and_wrong_thread_projections_are_refused() {
    let fixture = Fixture::start().await;
    assert!(fixture.resolve("unknown-thread").await.is_err());
    for path in [Value::Null, json!(""), json!("relative/checkout")] {
        fixture.chat.edit_thread(THREAD, |projection| {
            projection["thread"]["worktreePath"] = path;
        });
        let error = fixture.resolve(THREAD).await.unwrap_err();
        assert!(error.contains("no local worktree path"), "{error}");
    }
    fixture.chat.edit_thread(THREAD, |projection| {
        projection["thread"]["id"] = json!("wrong-thread");
        projection["thread"]["worktreePath"] = json!(CHECKOUT);
    });
    assert!(fixture.resolve(THREAD).await.is_err());
    fixture.host.shutdown().await;
}

#[tokio::test]
async fn the_authenticated_projection_does_not_follow_a_redirect() {
    use axum::{http::HeaderMap, response::Redirect, routing::get, Router};

    let other = FakeServer::start().await;
    let location = format!("{}/api/orchestration/threads/other", other.origin());
    let router = Router::new().route(
        "/api/orchestration/threads/selected",
        get(move |headers: HeaderMap| async move {
            assert_eq!(headers["authorization"], format!("Bearer {ROOT_BEARER}"));
            assert_eq!(headers[crate::pin::PROTOCOL_HEADER], T3_PIN.protocol_text());
            Redirect::temporary(&location)
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let bearer = BearerToken::new(ROOT_BEARER.into());
    assert!(matches!(
        read_local_worktree_projection(port, &bearer, "selected").await,
        Err(AuthCallError::Refused { status: 307 })
    ));
    assert!(other.seen().is_empty());
    server.abort();
}
