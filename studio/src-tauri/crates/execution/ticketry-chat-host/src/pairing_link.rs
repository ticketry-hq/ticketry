//! A pasted T3 Code pairing link, turned into the local port to contact and
//! the one-time code. Nothing is contacted here.
//!
//! Three link forms reach the user (spike, "Link forms"): the direct
//! `http://127.0.0.1:<port>/pair#token=<code>`, the app link
//! `t3code://pair?pairingUrl=<direct link>`, and the hosted
//! `https://<app>/pair?host=<origin>&label=…#token=<code>`, whose port comes
//! from `host`. Whatever host the link names, Ticketry only ever contacts
//! `127.0.0.1:<port>` (plan D10).

use std::fmt;

use reqwest::Url;

/// The characters of a T3 pairing code.
const CODE_ALPHABET: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CODE_LENGTH: usize = 12;
/// Ports below this are never a T3 server's.
const LOWEST_PORT: u16 = 1024;

/// A parsed link: the local port and the one-time code.
pub(crate) struct PairingLink {
    pub(crate) port: u16,
    code: String,
}

impl PairingLink {
    /// The origin Ticketry contacts for this link.
    pub(crate) fn local_origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The code, for the exchange request body only.
    pub(crate) fn code_for_exchange(&self) -> &str {
        &self.code
    }
}

impl fmt::Debug for PairingLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PairingLink")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

/// Why a pasted text is not a usable link. Carries no part of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkRefusal {
    NotAPairingLink,
    /// No port, or a port below 1024: made while T3 Code was reached by a
    /// hostname rather than set to this Mac only (Q17).
    NoPort,
}

/// Parses a pasted link.
pub(crate) fn parse_pairing_link(text: &str) -> Result<PairingLink, LinkRefusal> {
    let url = Url::parse(text.trim()).map_err(|_| LinkRefusal::NotAPairingLink)?;
    match url.scheme() {
        "t3code" => {
            let inner = query_value(&url, "pairingUrl").ok_or(LinkRefusal::NotAPairingLink)?;
            let inner = Url::parse(&inner).map_err(|_| LinkRefusal::NotAPairingLink)?;
            if !matches!(inner.scheme(), "http" | "https") {
                return Err(LinkRefusal::NotAPairingLink);
            }
            web_link(&inner)
        }
        "http" | "https" => web_link(&url),
        _ => Err(LinkRefusal::NotAPairingLink),
    }
}

/// A direct or hosted link: `/pair` with the code in the fragment.
fn web_link(url: &Url) -> Result<PairingLink, LinkRefusal> {
    if url.path().trim_end_matches('/') != "/pair" {
        return Err(LinkRefusal::NotAPairingLink);
    }
    let code = fragment_token(url).ok_or(LinkRefusal::NotAPairingLink)?;
    if !is_code(&code) {
        return Err(LinkRefusal::NotAPairingLink);
    }
    let port = match query_value(url, "host") {
        Some(host) => {
            let server = Url::parse(&host).map_err(|_| LinkRefusal::NotAPairingLink)?;
            server.port()
        }
        None => url.port(),
    };
    match port {
        Some(port) if port >= LOWEST_PORT => Ok(PairingLink { port, code }),
        _ => Err(LinkRefusal::NoPort),
    }
}

fn query_value(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn fragment_token(url: &Url) -> Option<String> {
    url.fragment()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
        .map(str::to_owned)
}

fn is_code(code: &str) -> bool {
    code.len() == CODE_LENGTH && code.chars().all(|c| CODE_ALPHABET.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "AB23CD45EF67";

    /// `base` with `name=value` added to its query, encoded.
    fn with_query(base: &str, name: &str, value: &str) -> String {
        let mut url = Url::parse(base).unwrap();
        url.query_pairs_mut().append_pair(name, value);
        url.to_string()
    }

    fn port_of(text: &str) -> Result<u16, LinkRefusal> {
        parse_pairing_link(text).map(|link| {
            assert_eq!(link.code_for_exchange(), CODE);
            link.port
        })
    }

    #[test]
    fn pairing_link_accepts_the_three_forms() {
        assert_eq!(port_of(&format!("http://127.0.0.1:47340/pair#token={CODE}")), Ok(47340));
        assert_eq!(port_of(&format!("  http://localhost:47343/pair/#token={CODE}\n")), Ok(47343));
        let direct = format!("http://127.0.0.1:47341/pair#token={CODE}");
        assert_eq!(port_of(&with_query("t3code://pair", "pairingUrl", &direct)), Ok(47341));
        let hosted = with_query("https://app.t3.codes/pair", "host", "http://127.0.0.1:47342");
        assert_eq!(port_of(&format!("{hosted}&label=Ticketry#token={CODE}")), Ok(47342));
    }

    #[test]
    fn pairing_link_without_a_usable_port_is_no_port() {
        for text in [
            format!("https://my-mac.tailnet.ts.net/pair#token={CODE}"),
            format!("http://127.0.0.1:80/pair#token={CODE}"),
            format!("http://127.0.0.1:1023/pair#token={CODE}"),
            format!("https://app.t3.codes/pair?host=https%3A%2F%2Fmy-mac.example#token={CODE}"),
        ] {
            assert_eq!(port_of(&text), Err(LinkRefusal::NoPort), "{text}");
        }
    }

    #[test]
    fn pairing_link_refuses_anything_else() {
        for text in [
            "",
            CODE,
            "not a url",
            "http://127.0.0.1:47340/pair",
            "http://127.0.0.1:47340/settings#token=AB23CD45EF67",
            "http://127.0.0.1:47340/pair#token=AB23CD45EF6",
            "http://127.0.0.1:47340/pair#token=AB23CD45EF678",
            "http://127.0.0.1:47340/pair#token=AB23CD45EF61",
            "http://127.0.0.1:47340/pair#token=ab23cd45ef67",
            "ftp://127.0.0.1:47340/pair#token=AB23CD45EF67",
        ] {
            assert_eq!(port_of(text), Err(LinkRefusal::NotAPairingLink), "{text}");
        }
        for inner in ["file:///pair#token=AB23CD45EF67", "not a url"] {
            let text = with_query("t3code://pair", "pairingUrl", inner);
            assert_eq!(port_of(&text), Err(LinkRefusal::NotAPairingLink), "{text}");
        }
    }

    #[test]
    fn pairing_link_never_shows_its_code() {
        let link = parse_pairing_link(&format!("http://127.0.0.1:47340/pair#token={CODE}")).unwrap();
        assert!(!format!("{link:?}").contains(CODE));
        assert_eq!(link.local_origin(), "http://127.0.0.1:47340");
    }
}
