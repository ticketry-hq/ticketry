//! Every call the phone link answers, and what each needs.

use std::{future::Future, sync::Arc};

use axum::{
    http::StatusCode,
    middleware,
    routing::{get, post},
    Router,
};
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

use crate::{
    admission, file_routes, graphql_routes, paired_devices::PairedDevices,
    pairing_code::PairingCodes, pairing_routes, refusal::Refusal, run_routes, trust_routes,
    PhoneLinkConfig, PhoneLinkHost,
};

const BASE_PATH: &str = "/phone-link";
const MAX_ID: usize = 200;

/// What outlives turning the link off and on.
pub(crate) struct LinkShared {
    pub(crate) config: PhoneLinkConfig,
    pub(crate) host: PhoneLinkHost,
    pub(crate) devices: PairedDevices,
    pub(crate) codes: PairingCodes,
}

/// One listener's view of the link.
#[derive(Clone)]
pub(crate) struct LinkState {
    pub(crate) shared: Arc<LinkShared>,
    /// Fires when this listener stops; every open stream ends with it.
    pub(crate) closing: CancellationToken,
}

pub(crate) fn router(link: LinkState) -> Router {
    let paired = Router::new()
        .route("/graphql", post(graphql_routes::execute))
        .route("/graphql/subscribe", post(graphql_routes::subscribe))
        .route(
            "/documents/{document_id}/{*asset_path}",
            get(file_routes::document),
        )
        .route("/attachments/{id}", get(file_routes::attachment))
        .route("/runs/start", post(run_routes::start))
        .route("/runs/{run_id}/conversation", get(run_routes::conversation))
        .route("/runs/{run_id}/reply", post(run_routes::reply))
        .route("/runs/{run_id}/answer", post(run_routes::answer))
        .route("/worktrees/{ticket_id}/trust", post(trust_routes::trust))
        .route_layer(middleware::from_fn_with_state(
            link.clone(),
            admission::require_phone,
        ));
    let open = Router::new()
        .route("/hello", get(pairing_routes::hello))
        .route("/pair", post(pairing_routes::pair));
    Router::new()
        .nest(BASE_PATH, open.merge(paired))
        .fallback(unknown)
        .layer(middleware::from_fn(admission::require_protocol))
        .with_state(link)
}

async fn unknown() -> Refusal {
    Refusal::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "The phone link has no such call.",
    )
}

/// Runs a write to its end even when the phone hangs up half way. The server
/// drops a handler with its connection, and a launch or message left half
/// sent would be held for recovery.
pub(crate) async fn to_its_end<T: Send + 'static>(
    write: impl Future<Output = Result<T, Refusal>> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::spawn(write)
        .await
        .unwrap_or_else(|error| Err(Refusal::refused("internal", error.to_string())))
}

/// Reads one JSON body, answering a malformed one in the link's own shape.
pub(crate) fn body<T: DeserializeOwned>(text: &str) -> Result<T, Refusal> {
    serde_json::from_str(text)
        .map_err(|error| Refusal::invalid_request(format!("The request is not valid: {error}")))
}

pub(crate) fn checked_id(id: &str, what: &str) -> Result<(), Refusal> {
    checked_length(id, what, MAX_ID)
}

pub(crate) fn checked_length(id: &str, what: &str, most: usize) -> Result<(), Refusal> {
    if id.trim().is_empty() || id.len() > most || id.chars().any(char::is_control) {
        return Err(Refusal::invalid_request(format!(
            "The {what} id is not valid."
        )));
    }
    Ok(())
}
