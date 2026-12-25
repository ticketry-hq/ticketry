//! Who may call: the right protocol first, then a sign-in this Mac still
//! accepts.

use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::Utc;

use crate::{refusal::Refusal, routes::LinkState};

/// Raised when a phone app and a Mac can no longer understand each other.
/// 2: the phone reads the Conversations of the whole project in one call.
/// 3: the phone reads document and attachment files.
pub(crate) const PROTOCOL: u32 = 3;
const PROTOCOL_HEADER: &str = "x-ticketry-phone-protocol";

/// Every call names its protocol. A web page cannot send this header without
/// a permission nothing here grants, so no page can call the link either.
pub(crate) async fn require_protocol(request: Request, next: Next) -> Response {
    let spoken = request
        .headers()
        .get(PROTOCOL_HEADER)
        .and_then(|value| value.to_str().ok());
    if spoken != Some(PROTOCOL.to_string().as_str()) {
        return Refusal::new(
            StatusCode::UPGRADE_REQUIRED,
            "needs_update",
            "The phone app and Ticketry on this Mac are different versions. Update both.",
        )
        .into_response();
    }
    next.run(request).await
}

/// Lets a paired phone through and hands the route its removal signal.
pub(crate) async fn require_phone(
    State(link): State<LinkState>,
    mut request: Request,
    next: Next,
) -> Response {
    let admitted =
        bearer(request.headers()).and_then(|token| link.shared.devices.admit(token, Utc::now()));
    let Some(phone) = admitted else {
        return Refusal::new(
            StatusCode::UNAUTHORIZED,
            "removed",
            "This Mac does not accept this phone. Pair it again.",
        )
        .into_response();
    };
    request.extensions_mut().insert(phone);
    next.run(request).await
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

/// Compares without telling, by its timing, where two secrets differ.
pub(crate) fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
}
