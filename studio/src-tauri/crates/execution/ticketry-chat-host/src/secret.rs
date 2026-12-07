//! Secrets the chat host holds only in memory: the bearer token issued by the
//! pinned CLI and the one-shot WebSocket ticket minted with it.
//!
//! Neither type is exported, serialized or formatted. `BearerToken` is declared
//! `pub` inside this private module only so the sealed `ChatEndpoint`
//! supertrait can name it under `deny(private_interfaces)`; `lib.rs` never
//! re-exports it, so no other crate can name it. `Debug` and `Display`
//! print a fixed redaction, and the buffer is overwritten with zeros on drop.
//! The only way out is [`expose_for_header`](BearerToken::expose_for_header),
//! whose callers put the value straight into a request.

use std::fmt;
use std::sync::atomic::{compiler_fence, Ordering};

use serde::{Deserialize, Deserializer};

/// Overwrites the string's bytes in place. Zero bytes keep it valid UTF-8.
fn wipe(value: &mut String) {
    // SAFETY: only NUL bytes are written, which keeps the buffer valid UTF-8.
    let bytes = unsafe { value.as_mut_vec() };
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// The secret text both wrappers hold: cloned on purpose, wiped on drop.
struct SecretText(String);

impl Clone for SecretText {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl Drop for SecretText {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl<'de> Deserialize<'de> for SecretText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self)
    }
}

/// The bearer token the pinned CLI issued for this supervisor's session.
#[derive(Clone, Deserialize)]
#[serde(transparent)]
pub struct BearerToken(SecretText);

/// A one-shot WebSocket ticket minted with the bearer.
#[derive(Clone, Deserialize)]
#[serde(transparent)]
pub(crate) struct WsTicket(SecretText);

impl BearerToken {
    pub(crate) fn new(value: String) -> Self {
        Self(SecretText(value))
    }

    /// The secret, for an `authorization` header only.
    pub(crate) fn expose_for_header(&self) -> &str {
        &self.0 .0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0 .0.is_empty()
    }
}

impl WsTicket {
    // A ticket is only ever deserialized outside tests.
    #[allow(dead_code)]
    pub(crate) fn new(value: String) -> Self {
        Self(SecretText(value))
    }

    /// The secret, for the connect URL only.
    pub(crate) fn expose_for_header(&self) -> &str {
        &self.0 .0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0 .0.is_empty()
    }
}

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken([redacted])")
    }
}

impl fmt::Debug for WsTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WsTicket([redacted])")
    }
}

impl fmt::Display for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl fmt::Display for WsTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum ChainError {
        Wrapped {
            token: BearerToken,
            ticket: WsTicket,
        },
    }

    #[test]
    fn debug_display_and_error_chains_never_show_the_value() {
        let token = BearerToken::new("tok-secret-value".to_owned());
        let ticket = WsTicket::new("ticket-secret-value".to_owned());
        assert_eq!(format!("{token:?}"), "BearerToken([redacted])");
        assert_eq!(format!("{ticket:?}"), "WsTicket([redacted])");
        assert_eq!(format!("{token}"), "[redacted]");
        let chain = format!(
            "{:?}",
            ChainError::Wrapped {
                token: token.clone(),
                ticket: ticket.clone()
            }
        );
        assert!(!chain.contains("secret-value"), "{chain}");
        assert_eq!(token.expose_for_header(), "tok-secret-value");
    }

    #[test]
    fn json_reads_into_the_wrapper_directly() {
        #[derive(Deserialize)]
        struct Issued {
            token: BearerToken,
        }
        let issued: Issued = serde_json::from_str(r#"{"token":"abc"}"#).unwrap();
        assert_eq!(issued.token.expose_for_header(), "abc");
    }

    #[test]
    fn wiping_zeroes_every_byte() {
        let mut value = "abc".to_owned();
        wipe(&mut value);
        assert_eq!(value.as_bytes(), &[0, 0, 0]);
    }
}
