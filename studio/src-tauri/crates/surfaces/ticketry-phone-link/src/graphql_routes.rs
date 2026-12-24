//! Ticketry's installed GraphQL endpoint, served to a paired phone.

use axum::{
    body::Body,
    extract::State,
    http::header,
    response::{IntoResponse, Response},
    Extension,
};
use serde::Deserialize;
use tauri_graphql::TransportApi;

use crate::{
    event_stream::event_stream,
    paired_devices::AdmittedPhone,
    refusal::Refusal,
    routes::{body, to_its_end, LinkState},
};

pub(crate) async fn execute(
    State(link): State<LinkState>,
    request: String,
) -> Result<Response, Refusal> {
    let api = link.shared.host.api.clone();
    let answer = to_its_end(async move { Ok(api.graphql_execute(request).await) }).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        answer,
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubscribeBody {
    subscription_id: String,
    request: String,
}

/// Streams one subscription until it completes, the phone hangs up or is
/// removed, or the link stops.
pub(crate) async fn subscribe(
    State(link): State<LinkState>,
    Extension(phone): Extension<AdmittedPhone>,
    request: String,
) -> Result<Response, Refusal> {
    let request: SubscribeBody = body(&request)?;
    if !tauri_graphql::valid_subscription_id(&request.subscription_id) {
        return Err(Refusal::invalid_request(
            "The subscription id is not valid.",
        ));
    }
    let frames = link
        .shared
        .host
        .api
        .graphql_subscription_stream(&request.request)
        .map_err(|response| Refusal::refused("subscription_refused", first_error(&response)))?;
    let closing = link.closing;
    let ended = async move {
        tokio::select! {
            () = phone.removed.cancelled() => {}
            () = closing.cancelled() => {}
        }
    };
    Ok((
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(event_stream(frames, ended)),
    )
        .into_response())
}

fn first_error(response: &str) -> String {
    serde_json::from_str::<serde_json::Value>(response)
        .ok()
        .and_then(|response| Some(response["errors"][0]["message"].as_str()?.to_owned()))
        .unwrap_or_else(|| "The live updates could not start.".to_owned())
}
