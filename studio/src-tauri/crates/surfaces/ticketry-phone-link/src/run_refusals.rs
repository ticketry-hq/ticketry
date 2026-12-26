//! Turning Run item's and the chat host's refusals into the phone's.

use axum::http::StatusCode;
use ticketry_launch::RunHostError;

use crate::refusal::Refusal;

const CHAT_HOST_UNAVAILABLE: &str = "chat_host_unavailable";
/// The word the chat host puts in a refusal for a request already answered.
const REQUEST_CLOSED: &str = "request_closed";

pub(crate) fn chat_host_unavailable() -> Refusal {
    Refusal::new(
        StatusCode::SERVICE_UNAVAILABLE,
        CHAT_HOST_UNAVAILABLE,
        "Chat is not running on the Mac.",
    )
}

/// Run item refuses with a stable code; anything else is a fault's own text.
pub(crate) fn start_refused(reason: String) -> Refusal {
    if reason == CHAT_HOST_UNAVAILABLE {
        return chat_host_unavailable();
    }
    let stable = !reason.is_empty()
        && reason
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if stable {
        Refusal::refused(reason, "Ticketry did not start this agent.")
    } else {
        Refusal::refused("run_start_failed", reason)
    }
}

pub(crate) fn host_refused(error: RunHostError) -> Refusal {
    match error {
        RunHostError::Unavailable => chat_host_unavailable(),
        // The chat host has no chat for this run: a terminal's, another
        // board's, or none at all.
        RunHostError::Unsupported => Refusal::new(
            StatusCode::NOT_FOUND,
            "run_not_found",
            "This Mac has no chat for that agent.",
        ),
        RunHostError::Rejected { message } if message.contains(REQUEST_CLOSED) => Refusal::new(
            StatusCode::CONFLICT,
            REQUEST_CLOSED,
            "This was already answered.",
        ),
        RunHostError::Rejected { message } => Refusal::refused("chat_refused", message),
        RunHostError::Storage { message } => Refusal::refused("run_storage_failed", message),
        RunHostError::Pending { message } => Refusal::refused("outcome_pending", message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stable_codes_become_the_code() {
        for (reason, status, code) in [
            ("ticket_closed", 422, "ticket_closed"),
            ("chat_host_unavailable", 503, "chat_host_unavailable"),
            ("disk I/O error", 422, "run_start_failed"),
            ("", 422, "run_start_failed"),
        ] {
            let refusal = start_refused(reason.to_owned());
            assert_eq!(
                (refusal.status.as_u16(), refusal.code.as_str()),
                (status, code),
                "{reason}"
            );
        }
    }
}
