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
    use crate::pin::{T3Pin, T3_PIN};
    use crate::release_pin::t3_release_pin;

    /// The phone check holds for a server pin only at its version and protocol.
    fn phone_check(phone: &PhoneAppPin, server: &T3Pin) -> Result<(), &'static str> {
        if phone.checked_for_server != server.version {
            return Err("T3_PIN moved: redo the phone app check and update PHONE_APP_PIN");
        }
        if phone.protocol != server.protocol {
            return Err("T3_PIN's protocol moved: redo the phone app check");
        }
        Ok(())
    }

    /// The pin with its version, then its protocol, moved alone. Derived
    /// from `server`, so the next pin upgrade does not break the test.
    fn moved_alone(server: &T3Pin) -> [T3Pin; 2] {
        let version: &'static str = Box::leak(format!("{}-moved", server.version).into_boxed_str());
        [
            T3Pin { version, ..*server },
            T3Pin { protocol: server.protocol + 1, ..*server },
        ]
    }

    fn assert_moves_are_caught(phone: &PhoneAppPin, server: &T3Pin) {
        assert_eq!(phone_check(phone, server), Ok(()));
        for moved in moved_alone(server) {
            assert!(phone_check(phone, &moved).is_err(), "{moved:?}");
        }
    }

    #[test]
    fn phone_app_pin_matches_server_pin() {
        assert_eq!(phone_check(&PHONE_APP_PIN, &T3_PIN), Ok(()));
    }

    #[test]
    fn phone_app_pin_check_fails_when_the_server_pin_moves_alone() {
        let committed = T3Pin::of(t3_release_pin());
        assert_moves_are_caught(&PHONE_APP_PIN, &committed);
        // The same holds once the pin-upgrade script has moved both pins.
        // (Assignments, so the script's one-field rewrite finds only the pin.)
        let (mut upgraded, mut phone) = (committed, PHONE_APP_PIN);
        (upgraded.version, upgraded.protocol) = ("0.1.15", 3);
        (phone.checked_for_server, phone.protocol) = ("0.1.15", 3);
        assert_moves_are_caught(&phone, &upgraded);
    }
}
