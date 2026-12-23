use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use super::*;

/// A T3 with one thread, `t`, of three runs, which records what was read.
struct Server {
    origin: String,
    reads: Reads,
    task: tokio::task::JoinHandle<()>,
}

type Reads = Arc<Mutex<Vec<&'static str>>>;

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn snapshot(more: Option<bool>) -> Value {
    let runs: Vec<Value> = (1..=3)
        .map(|ordinal| json!({"id": format!("run-{ordinal}"), "ordinal": ordinal}))
        .collect();
    let mut answer = json!({"snapshotSequence": 9, "projection": {"thread": {}, "runs": runs}});
    if let Some(more) = more {
        answer["hasMoreHistory"] = json!(more);
    }
    answer
}

fn answer(id: &str, body: Value) -> Response {
    if id == "t" {
        return Json(body).into_response();
    }
    let missing = json!({"code": "not_found", "reason": "thread_not_found"});
    (StatusCode::NOT_FOUND, Json(missing)).into_response()
}

async fn whole(State(reads): State<Reads>, Path(id): Path<String>) -> Response {
    reads.lock().unwrap().push("whole");
    answer(&id, snapshot(None))
}

async fn bounded(State(reads): State<Reads>, Path(id): Path<String>) -> Response {
    reads.lock().unwrap().push("bounded");
    answer(&id, snapshot(Some(true)))
}

impl Server {
    async fn start(knows_bounded: bool) -> Self {
        let reads = Reads::default();
        let mut router = Router::new().route("/api/orchestration/threads/{id}", get(whole));
        if knows_bounded {
            router = router.route("/api/orchestration/threads/{id}/bounded", get(bounded));
        }
        let router = router.with_state(reads.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            origin,
            reads,
            task,
        }
    }

    async fn runs_read_from(&self, ordinal: i64) -> usize {
        let bearer = BearerToken::new("tok".into());
        match fetch_snapshot(&self.origin, &bearer, "t", ordinal).await {
            SnapshotRead::Present(snapshot) => snapshot.projection.runs.len(),
            other => panic!("{other:?}"),
        }
    }

    fn reads(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.reads.lock().unwrap())
    }
}

#[tokio::test]
async fn a_thread_followed_turn_by_turn_is_never_read_whole() {
    let server = Server::start(true).await;
    assert_eq!(server.runs_read_from(3).await, 3, "every run is listed");
    assert_eq!(
        server.runs_read_from(4).await,
        3,
        "nothing new since the last turn"
    );
    assert_eq!(
        standing_with_bearer(&server.origin, "tok", "t").await,
        ThreadStanding::Present
    );
    assert_eq!(server.reads(), ["bounded"; 3]);
}

#[tokio::test]
async fn catching_up_on_several_turns_reads_the_whole_history_once() {
    let server = Server::start(true).await;
    server.runs_read_from(1).await;
    assert_eq!(server.reads(), ["bounded", "whole"]);
}

#[tokio::test]
async fn a_t3_without_the_bounded_route_is_read_whole() {
    let server = Server::start(false).await;
    assert_eq!(server.runs_read_from(3).await, 3);
    assert_eq!(server.reads(), ["whole"]);
}

#[tokio::test]
async fn a_missing_thread_is_missing_at_the_first_answer() {
    let server = Server::start(true).await;
    assert_eq!(
        standing_with_bearer(&server.origin, "tok", "gone").await,
        ThreadStanding::Missing
    );
    assert_eq!(server.reads(), ["bounded"]);
}
