//! Why a phone link request failed, in the words the page understands.
//!
//! The codes are `PhoneLinkErrorCode` in `studio/src/phone/link/phoneLink.ts`.
//! Nothing here carries the sign-in or a request body.

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LinkFailureCode {
    Unreachable,
    Removed,
    NeedsUpdate,
    CodeRefused,
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LinkFailure {
    pub(crate) code: LinkFailureCode,
    pub(crate) message: String,
    pub(crate) reason: Option<String>,
}

/// The phone link's own error body.
#[derive(Deserialize)]
struct RefusalBody {
    code: String,
    message: String,
}

impl LinkFailure {
    fn new(code: LinkFailureCode, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
            reason: None,
        }
    }

    pub(crate) fn unreachable() -> Self {
        Self::new(
            LinkFailureCode::Unreachable,
            "Your Mac did not answer. Check that it is awake and Ticketry is open.",
        )
    }

    pub(crate) fn needs_update() -> Self {
        Self::new(
            LinkFailureCode::NeedsUpdate,
            "This app and Ticketry on your Mac are different versions. Update both.",
        )
    }

    pub(crate) fn removed() -> Self {
        Self::new(
            LinkFailureCode::Removed,
            "Your Mac no longer accepts this phone. Pair it again.",
        )
    }

    pub(crate) fn not_paired() -> Self {
        Self::new(
            LinkFailureCode::Removed,
            "This phone is not paired with a Mac.",
        )
    }

    pub(crate) fn refused(reason: &str, message: &str) -> Self {
        Self {
            reason: Some(reason.to_owned()),
            ..Self::new(LinkFailureCode::Refused, message)
        }
    }

    /// Maps an answer outside 2xx.
    ///
    /// Tailscale Serve answers 502 for a Mac that is up while Ticketry is not,
    /// so a gateway status without the phone link's own body means nobody
    /// answered.
    pub(crate) fn from_answer(status: StatusCode, body: &[u8]) -> Self {
        match status {
            StatusCode::UNAUTHORIZED => return Self::removed(),
            StatusCode::UPGRADE_REQUIRED => return Self::needs_update(),
            _ => {}
        }
        match serde_json::from_slice::<RefusalBody>(body) {
            Ok(body) if body.code == "code_refused" => {
                Self::new(LinkFailureCode::CodeRefused, &body.message)
            }
            Ok(body) => Self::refused(&body.code, &body.message),
            Err(_)
                if matches!(
                    status,
                    StatusCode::BAD_GATEWAY
                        | StatusCode::SERVICE_UNAVAILABLE
                        | StatusCode::GATEWAY_TIMEOUT
                ) =>
            {
                Self::unreachable()
            }
            Err(_) => Self::unexpected_answer(),
        }
    }

    pub(crate) fn unexpected_answer() -> Self {
        Self::refused(
            "unexpected_answer",
            "Your Mac gave an answer this app does not understand.",
        )
    }
}
