//! The noncredentialed preflight for a remote chat view.

use reqwest::Url;

use crate::attached_auth_http::{DescriptorRead, read_descriptor_on_origin};
use crate::pin::T3_PIN;

// Bound what Ticketry puts in a URL. T3's general ThreadId schema has no limit.
const MAX_THREAD_ID_BYTES: usize = 4096;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RemoteChatViewPreflight {
    Compatible { origin: String, thread_url: String },
    VersionMismatch { thread_url: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RemoteChatViewRefusal {
    UnusableLinkAddress,
    WrongEnvironment,
    Unreachable,
    InvalidThread,
}

/// Checks one address supplied by this Mac's T3 Code for its verified link.
/// The caller holds that link and owns the remote run-to-thread lookup.
/// This check sends no credential and follows no redirect. An incompatible
/// build receives only a plain external thread URL on the verified origin.
pub async fn preflight_remote_chat_view(
    linked_origin: &str,
    expected_environment: &str,
    thread_id: &str,
) -> Result<RemoteChatViewPreflight, RemoteChatViewRefusal> {
    let mut thread_url = Url::parse(linked_origin)
        .ok()
        .filter(is_bare_http_origin)
        .ok_or(RemoteChatViewRefusal::UnusableLinkAddress)?;
    if !valid_environment_id(expected_environment) || !valid_thread_id(thread_id) {
        return Err(RemoteChatViewRefusal::InvalidThread);
    }
    let origin = thread_url.origin().ascii_serialization();
    let descriptor = match read_descriptor_on_origin(&origin).await {
        DescriptorRead::Answered(descriptor) => descriptor,
        DescriptorRead::NotT3 | DescriptorRead::NotAnswering => {
            return Err(RemoteChatViewRefusal::Unreachable);
        }
    };
    if descriptor.environment_id != expected_environment {
        return Err(RemoteChatViewRefusal::WrongEnvironment);
    }
    thread_url
        .path_segments_mut()
        .map_err(|_| RemoteChatViewRefusal::UnusableLinkAddress)?
        .clear()
        .push(expected_environment)
        .push(thread_id);
    let thread_url = thread_url.to_string();
    if descriptor.orchestration_protocol_version != T3_PIN.protocol {
        return Ok(RemoteChatViewPreflight::VersionMismatch { thread_url });
    }
    Ok(RemoteChatViewPreflight::Compatible { origin, thread_url })
}

fn is_bare_http_origin(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}

pub(crate) fn valid_environment_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(crate) fn valid_thread_id(value: &str) -> bool {
    // T3 thread IDs are opaque. Delegated IDs can contain literal percent
    // escapes, which the URL path builder encodes as part of the ID.
    !value.is_empty()
        && value.len() <= MAX_THREAD_ID_BYTES
        && value == value.trim()
        && !matches!(value, "." | "..")
        && !value
            .chars()
            .any(|character| character.is_control() || matches!(character, '/' | '\\' | '?' | '#'))
}

#[cfg(test)]
mod tests;
