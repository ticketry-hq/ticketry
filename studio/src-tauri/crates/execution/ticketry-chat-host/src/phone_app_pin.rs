//! Which T3 phone app the pinned server was checked against.
//!
//! The phone app refuses any server whose orchestration protocol differs from
//! its own: a newer app asks the user to update the server, an older one to
//! update the app. Session metadata carries no app version, so Ticketry cannot
//! read the phone's version at run time; instead this record names what was
//! checked, and a test fails whenever [`crate::T3_PIN`] moves without it.

/// The phone app check made for one server pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhoneAppPin {
    /// The server release the check was made for.
    pub checked_for_server: &'static str,
    /// The orchestration protocol the phone app speaks.
    pub protocol: u32,
    /// The app version named in that release's source.
    pub app_version_in_source: &'static str,
    /// Where the facts were read.
    pub source: &'static str,
    /// Whether the store's current app version was checked too.
    pub store_version_checked: bool,
}

/// The phone app check for the current server pin.
pub const PHONE_APP_PIN: PhoneAppPin = PhoneAppPin {
    checked_for_server: "0.1.14",
    protocol: 2,
    app_version_in_source: "2.5.0",
    source: "t3code v0.1.14: apps/mobile/app.config.ts:241, \
             packages/client-runtime/src/connection/compatibility.ts",
    store_version_checked: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin::T3_PIN;

    #[test]
    fn phone_app_pin_matches_server_pin() {
        assert_eq!(
            PHONE_APP_PIN.checked_for_server, T3_PIN.version,
            "T3_PIN moved: redo the phone app check and update PHONE_APP_PIN"
        );
        assert_eq!(PHONE_APP_PIN.protocol, T3_PIN.protocol);
    }
}
