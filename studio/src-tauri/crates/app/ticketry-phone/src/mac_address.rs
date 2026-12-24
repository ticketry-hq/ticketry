//! The address a person types to reach their Mac.

use std::net::IpAddr;

use reqwest::Url;

use crate::link_failure::LinkFailure;

/// Everything the phone link serves is below this path.
pub(crate) const PHONE_LINK_BASE_PATH: &str = "/phone-link";

/// Returns the address as a bare origin, `https://mac.example.ts.net:8443`.
///
/// Plain http is accepted only for this computer: the sign-in travels in every
/// request, so any other address must be encrypted.
pub(crate) fn normalized_mac_address(typed: &str) -> Result<String, LinkFailure> {
    let url = Url::parse(typed.trim()).map_err(|_| {
        invalid("Enter the full address from Ticketry on your Mac, starting with https://.")
    })?;
    let secure_enough = match url.scheme() {
        "https" => true,
        "http" => is_loopback(&url),
        _ => false,
    };
    if !secure_enough {
        return Err(invalid("The address must start with https://."));
    }
    let path = url.path().trim_end_matches('/');
    let only_an_address = url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && (path.is_empty() || path == PHONE_LINK_BASE_PATH);
    if !only_an_address {
        return Err(invalid(
            "Enter only the address from Ticketry on your Mac, with nothing after it.",
        ));
    }
    Ok(url.origin().ascii_serialization())
}

fn is_loopback(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn invalid(message: &str) -> LinkFailure {
    LinkFailure::refused("address_invalid", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_origin() {
        for (typed, expected) in [
            ("http://127.0.0.1:45210", "http://127.0.0.1:45210"),
            (" http://127.0.0.1:45210/ ", "http://127.0.0.1:45210"),
            (
                "http://localhost:45210/phone-link/",
                "http://localhost:45210",
            ),
            ("http://[::1]:45210", "http://[::1]:45210"),
            (
                "https://mini.example.ts.net:8443/",
                "https://mini.example.ts.net:8443",
            ),
        ] {
            assert_eq!(
                normalized_mac_address(typed).as_deref(),
                Ok(expected),
                "{typed}"
            );
        }
    }

    #[test]
    fn refuses_plain_http_beyond_this_computer_and_anything_that_is_not_an_address() {
        for typed in [
            "http://mini.example.ts.net:8443",
            "http://100.64.0.1:45210",
            "http://127.0.0.1.example.com",
            "mini.example.ts.net",
            "file:///etc/hosts",
            "",
            "https://user:secret@mini.example.ts.net",
            "https://mini.example.ts.net/other",
            "https://mini.example.ts.net/?next=1",
        ] {
            let failure = normalized_mac_address(typed).expect_err(typed);
            assert_eq!(
                failure.reason.as_deref(),
                Some("address_invalid"),
                "{typed}"
            );
        }
    }
}
