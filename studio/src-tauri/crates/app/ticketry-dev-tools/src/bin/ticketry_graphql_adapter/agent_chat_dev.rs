//! Browser development: what the page may know about the T3 chat endpoint.
//!
//! The browser runtime cannot host a chat web view, so a chat tab there shows
//! a link to the thread instead. `GET /agent-chat-dev` returns the public view
//! of the `TICKETRY_AGENT_CHAT_DEV` file (origin, environment id, run-to-thread
//! map). The bearer token file and pairing command never leave this process;
//! the route answers 404 when no file is configured.

use std::sync::Arc;

use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use ticketry_chat_host::{DevEndpoint, PublicChatEndpoint};

/// Where the adapter publishes the chat endpoint's public view.
pub(super) const AGENT_CHAT_DEV_PATH: &str = "/agent-chat-dev";

/// The route, reading the development file once when the adapter starts.
pub(super) fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    let endpoint = match DevEndpoint::from_environment() {
        Ok(endpoint) => endpoint.map(|endpoint| endpoint.public_view()),
        Err(error) => {
            eprintln!("[agent-chat] development endpoint ignored: {error}");
            None
        }
    };
    routes_for(endpoint)
}

fn routes_for<S>(endpoint: Option<PublicChatEndpoint>) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(AGENT_CHAT_DEV_PATH, get(agent_chat_dev_route))
        .with_state(Arc::new(endpoint))
}

async fn agent_chat_dev_route(
    State(endpoint): State<Arc<Option<PublicChatEndpoint>>>,
    headers: HeaderMap,
) -> Response {
    if let Err(reason) = super::local_request_gate(&headers) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    let Some(endpoint) = endpoint.as_ref().clone() else {
        return (StatusCode::NOT_FOUND, "agent chat is not configured").into_response();
    };
    let mut response = Json(endpoint).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    async fn serve(endpoint: Option<PublicChatEndpoint>) -> std::net::SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind agent chat listener");
        let address = listener.local_addr().expect("listener address");
        tokio::spawn(async move {
            axum::serve(listener, routes_for::<()>(endpoint))
                .await
                .expect("serve agent chat route");
        });
        address
    }

    async fn get(address: std::net::SocketAddr, origin: &str) -> reqwest::Response {
        reqwest::Client::new()
            .get(format!("http://{address}{AGENT_CHAT_DEV_PATH}"))
            .header("Origin", origin)
            .send()
            .await
            .expect("request agent chat endpoint")
    }

    fn configured(directory: &Path) -> PublicChatEndpoint {
        let file = directory.join("agent-chat-dev.json");
        std::fs::write(
            &file,
            serde_json::json!({
                "origin": "http://127.0.0.1:47313",
                "environmentId": "env-1",
                "threads": { "run-1": "thread-1" },
                "bearerTokenFile": directory.join("session.token"),
                "pairingCommand": [directory.join("mint.sh")],
            })
            .to_string(),
        )
        .expect("write development file");
        DevEndpoint::from_file(&file)
            .expect("valid development file")
            .public_view()
    }

    #[tokio::test]
    async fn agent_chat_dev_publishes_only_the_public_view() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let address = serve(Some(configured(directory.path()))).await;
        let response = get(address, "http://127.0.0.1:5174").await;
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body = response.text().await.expect("body");
        let published: serde_json::Value = serde_json::from_str(&body).expect("JSON");
        assert_eq!(
            published,
            serde_json::json!({
                "origin": "http://127.0.0.1:47313",
                "environmentId": "env-1",
                "threads": { "run-1": "thread-1" },
            })
        );
        for secret in [
            "bearerTokenFile",
            "pairingCommand",
            "session.token",
            "mint.sh",
        ] {
            assert!(!body.contains(secret), "{secret} leaked");
        }
    }

    #[tokio::test]
    async fn agent_chat_dev_is_absent_without_a_file() {
        let address = serve(None).await;
        assert_eq!(
            get(address, "http://127.0.0.1:5174").await.status(),
            reqwest::StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn agent_chat_dev_rejects_non_loopback_origins() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let address = serve(Some(configured(directory.path()))).await;
        assert_eq!(
            get(address, "https://malicious.example").await.status(),
            reqwest::StatusCode::FORBIDDEN
        );
    }
}
