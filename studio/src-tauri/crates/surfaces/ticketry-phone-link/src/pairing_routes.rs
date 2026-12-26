//! The two calls that need no sign-in: who this Mac is, and pairing.

use axum::{extract::State, http::StatusCode, Json};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    admission::PROTOCOL,
    refusal::Refusal,
    routes::{body, LinkState},
};

const MAX_DEVICE_NAME: usize = 80;

pub(crate) async fn hello(State(link): State<LinkState>) -> Json<Value> {
    let config = &link.shared.config;
    Json(json!({
        "service": "ticketry-phone-link",
        "protocol": PROTOCOL,
        "macId": link.shared.devices.mac_id(),
        "macName": config.mac_name,
        "appVersion": config.app_version,
        "edition": config.edition,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairBody {
    code: String,
    device_name: String,
}

pub(crate) async fn pair(
    State(link): State<LinkState>,
    request: String,
) -> Result<Json<Value>, Refusal> {
    let request: PairBody = body(&request)?;
    let name = request.device_name.trim();
    // Checked before the code, so a bad name does not spend it.
    if name.is_empty()
        || name.chars().count() > MAX_DEVICE_NAME
        || name.chars().any(char::is_control)
    {
        return Err(Refusal::refused(
            "device_name_invalid",
            "Give this phone a short name.",
        ));
    }
    let now = Utc::now();
    if !link.shared.codes.redeem(&request.code, now) {
        return Err(Refusal::new(
            StatusCode::FORBIDDEN,
            "code_refused",
            "That code is wrong, used or expired. Get a new one on the Mac.",
        ));
    }
    let phone = link
        .shared
        .devices
        .add(name, now)
        .map_err(|error| Refusal::refused("phone_not_saved", error))?;
    Ok(Json(json!({
        "token": phone.token,
        "deviceId": phone.id,
        "macId": link.shared.devices.mac_id(),
        "macName": link.shared.config.mac_name,
    })))
}
