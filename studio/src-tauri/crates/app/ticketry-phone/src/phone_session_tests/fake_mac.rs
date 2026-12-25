//! A stand-in for the Mac's phone link, on a random loopback port.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Router;
use serde_json::{json, Value};
use tokio::sync::mpsc;

pub(super) const TOKEN: &str = "invented-token";

/// One request the Mac received.
#[derive(Clone, Debug)]
pub(super) struct Heard {
    pub(super) call: String,
    pub(super) authorization: Option<String>,
    pub(super) protocol: Option<String>,
    pub(super) body: Value,
}

#[derive(Default)]
struct Script {
    heard: Vec<Heard>,
    /// Replaces the ordinary answer of every call.
    answer: Option<(StatusCode, String)>,
    /// What comes with it when it is a file.
    file: Option<[(&'static str, &'static str); 2]>,
    stream: Option<mpsc::UnboundedReceiver<Bytes>>,
    /// How long it thinks before each answer.
    delay: Option<Duration>,
}

#[derive(Clone, Default)]
pub(super) struct FakeMac {
    script: Arc<Mutex<Script>>,
    pub(super) address: String,
}

impl FakeMac {
    pub(super) async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mac = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            ..Self::default()
        };
        let router = Router::new().fallback(serve).with_state(mac.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        mac
    }

    pub(super) fn answers(&self, status: u16, body: impl ToString) {
        let status = StatusCode::from_u16(status).unwrap();
        self.script.lock().unwrap().answer = Some((status, body.to_string()));
    }

    pub(super) fn serves_file(&self, kind: &'static str, etag: &'static str, body: &str) {
        self.answers(200, body);
        self.script.lock().unwrap().file = Some([("content-type", kind), ("etag", etag)]);
    }

    pub(super) fn never_answers(&self) {
        self.answers_after(Duration::from_secs(60));
    }

    pub(super) fn answers_after(&self, delay: Duration) {
        self.script.lock().unwrap().delay = Some(delay);
    }

    /// The next subscription's body; dropping the sender ends it.
    pub(super) fn stream(&self) -> mpsc::UnboundedSender<Bytes> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.script.lock().unwrap().stream = Some(receiver);
        sender
    }

    pub(super) fn heard(&self) -> Vec<Heard> {
        self.script.lock().unwrap().heard.clone()
    }

    pub(super) fn calls(&self) -> Vec<String> {
        self.heard().into_iter().map(|heard| heard.call).collect()
    }
}

async fn serve(State(mac): State<FakeMac>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let header = |name: &str| {
        let value = parts.headers.get(name)?;
        Some(value.to_str().unwrap().to_owned())
    };
    let (authorization, protocol) = (header("authorization"), header("x-ticketry-phone-protocol"));
    let call = format!("{} {}", parts.method, parts.uri);
    let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    let (answer, file, stream, delay) = {
        let mut script = mac.script.lock().unwrap();
        script.heard.push(Heard {
            call: call.clone(),
            authorization,
            protocol,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
        });
        let stream = call
            .ends_with("/subscribe")
            .then(|| script.stream.take())
            .flatten();
        (script.answer.clone(), script.file, stream, script.delay)
    };
    if let Some(delay) = delay {
        tokio::time::sleep(delay).await;
    }
    if let Some((status, body)) = answer {
        return match file {
            Some(headers) => (status, headers, body).into_response(),
            None => (status, body).into_response(),
        };
    }
    if let Some(stream) = stream {
        return Body::from_stream(futures_util::stream::unfold(
            stream,
            |mut stream| async move {
                let chunk = stream.recv().await?;
                Some((Ok::<_, Infallible>(chunk), stream))
            },
        ))
        .into_response();
    }
    let answer = match call.as_str() {
        "GET /phone-link/hello" => json!({
            "service": "ticketry-phone-link", "protocol": 3, "macId": "mac-1",
            "macName": "Desk Mac", "appVersion": "0.0.0", "edition": "pocock",
        }),
        "POST /phone-link/pair" => json!({
            "token": TOKEN, "deviceId": "device-1", "macId": "mac-1", "macName": "Desk Mac",
        }),
        _ => json!({ "answered": call }),
    };
    answer.to_string().into_response()
}
