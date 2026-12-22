use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use super::*;
use crate::run_threads::RunThread;
use crate::test_support::{FakeServer, FakeT3};

struct Fixture {
    _dir: tempfile::TempDir,
    _fake: FakeT3,
    dev: Arc<dyn ChatEndpoint>,
    supervised: Arc<dyn ChatEndpoint>,
}

fn fixture(server: &FakeServer) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("mint.sh");
    std::fs::write(
        &program,
        "#!/bin/sh\necho '{\"credential\":\"pair-secret+1\"}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(dir.path().join("token"), "tok-dev\n").unwrap();
    let file = dir.path().join("dev.json");
    std::fs::write(
        &file,
        serde_json::json!({
            "origin": server.origin(),
            "environmentId": "env-fake",
            "threads": {"run-1": "present"},
            "bearerTokenFile": dir.path().join("token"),
            "pairingCommand": [program],
        })
        .to_string(),
    )
    .unwrap();
    let fake = FakeT3::new();
    let supervised = SupervisedEndpoint::new(
        fake.config(server.port()),
        "env-fake".into(),
        "sess-1".into(),
        BearerToken::new("tok-supervised".into()),
    );
    Fixture {
        dev: Arc::new(DevEndpoint::from_file(&file).unwrap()),
        supervised: Arc::new(supervised),
        _dir: dir,
        _fake: fake,
    }
}

#[tokio::test]
async fn both_endpoints_satisfy_the_contract() {
    let server = FakeServer::start().await;
    let fixture = fixture(&server);
    for endpoint in [&fixture.dev, &fixture.supervised] {
        assert_eq!(endpoint.origin(), server.origin());
        assert_eq!(endpoint.thread_path("t"), "/env-fake/t");
        // A delegated child's id is one segment, encoded as T3's router
        // builds it, so the route lock never reads the page as drifting.
        assert_eq!(
            endpoint.thread_path("thread:delegated-task:ticketry-delegate-1"),
            "/env-fake/thread%3Adelegated-task%3Aticketry-delegate-1"
        );
        assert!(endpoint.is_on_origin(&format!("{}/env-fake/t", server.origin())));
        assert!(!endpoint.is_on_origin(&format!("{}0/x", server.origin())));
        let debug = format!("{endpoint:?} {:?}", endpoint.public_view());
        assert!(!debug.contains("tok-"), "{debug}");
        let token = endpoint.mint_pairing_token().await.unwrap();
        assert_eq!(token.expose_for_url_fragment(), "pair-secret%2B1");
        assert_eq!(
            endpoint.thread_standing("present").await,
            ThreadStanding::Present
        );
        assert_eq!(
            endpoint.thread_standing("gone").await,
            ThreadStanding::Missing
        );
    }
}

#[tokio::test]
async fn the_dev_map_answers_only_in_dev_mode() {
    let server = FakeServer::start().await;
    let fixture = fixture(&server);
    assert_eq!(
        fixture.dev.thread_for_run("run-1").await,
        Ok(RunThread::Thread("present".to_owned()))
    );
    assert_eq!(
        fixture.dev.thread_for_run("run-2").await,
        Ok(RunThread::NoThread)
    );
    assert_eq!(
        fixture.supervised.thread_for_run("run-1").await,
        Ok(RunThread::NoThread)
    );
    assert!(fixture.supervised.public_view().threads.is_empty());
}

#[tokio::test]
async fn supervised_pairing_runs_the_pinned_cli_against_its_home() {
    let server = FakeServer::start().await;
    let fixture = fixture(&server);
    fixture.supervised.mint_pairing_token().await.unwrap();
    let args = fixture._fake.read("auth.args");
    assert!(
        args.starts_with("auth pairing create --json --ttl 5m"),
        "{args}"
    );
    assert!(args.contains("--base-dir "), "{args}");
}

#[tokio::test]
async fn an_unreadable_dev_bearer_is_unreachable() {
    let server = FakeServer::start().await;
    let fixture = fixture(&server);
    std::fs::remove_file(fixture._dir.path().join("token")).unwrap();
    assert_eq!(
        fixture.dev.thread_standing("present").await,
        ThreadStanding::Unreachable
    );
}
