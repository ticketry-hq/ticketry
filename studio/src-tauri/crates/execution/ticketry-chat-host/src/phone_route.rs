//! The route from a phone to this chat host, kept beside the host's own files.
//!
//! The user either gives an address that reaches this Mac (Tailscale Serve or
//! another proxy in front of the loopback sidecar) or uses T3 Connect. The
//! choice lives in `<data dir>/chat-host/phone-route.json`, mode 0600, written
//! to a temporary file and renamed. It is not an app setting and not in the
//! database: only the desktop process that owns this sidecar home uses it.
//! T3 Connect mode keeps the last address, so switching back restores it.

use std::io::Write as _;
use std::net::IpAddr;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::host_config::ChatHostConfig;
use crate::phone_access::PhoneAccessError;

/// How a phone reaches this chat host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PhoneRoute {
    /// Nothing saved yet.
    NotSet,
    /// An address that reaches this Mac, as `scheme://host[:port]`.
    Address { origin: String },
    /// T3 Connect, keeping the last address saved.
    #[serde(rename_all = "camelCase")]
    T3Connect {
        #[serde(default, alias = "origin", skip_serializing_if = "Option::is_none")]
        last_origin: Option<String>,
    },
}

/// The saved route. A missing file is `NotSet`; one that does not parse is
/// `RouteUnreadable`.
pub(crate) async fn load_phone_route(
    config: &ChatHostConfig,
) -> Result<PhoneRoute, PhoneAccessError> {
    read_route(&config.phone_route_path())
}

fn read_route(path: &Path) -> Result<PhoneRoute, PhoneAccessError> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| PhoneAccessError::RouteUnreadable),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PhoneRoute::NotSet),
        Err(_) => Err(PhoneAccessError::RouteUnreadable),
    }
}

/// Normalises and saves `route`, returning what was stored. T3 Connect with
/// no last address keeps the address already saved.
pub(crate) async fn save_phone_route(
    config: &ChatHostConfig,
    route: PhoneRoute,
) -> Result<PhoneRoute, PhoneAccessError> {
    let path = config.phone_route_path();
    let route = match route {
        PhoneRoute::NotSet => PhoneRoute::NotSet,
        PhoneRoute::Address { origin } => PhoneRoute::Address {
            origin: normalize_address(&origin)?,
        },
        PhoneRoute::T3Connect {
            last_origin: Some(origin),
        } => PhoneRoute::T3Connect {
            last_origin: Some(normalize_address(&origin)?),
        },
        PhoneRoute::T3Connect { last_origin: None } => PhoneRoute::T3Connect {
            last_origin: match read_route(&path) {
                Ok(PhoneRoute::Address { origin }) => Some(origin),
                Ok(PhoneRoute::T3Connect { last_origin }) => last_origin,
                _ => None,
            },
        },
    };
    write_route(&path, &route).map_err(|_| PhoneAccessError::RouteNotSaved)?;
    Ok(route)
}

fn write_route(path: &Path, route: &PhoneRoute) -> std::io::Result<()> {
    let folder = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let temporary = folder.join(format!(".phone-route.json.{}.tmp", std::process::id()));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(&serde_json::to_vec(route).map_err(std::io::Error::other)?)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// `input` as `scheme://host[:port]`, or the reason it was refused: empty,
/// scheme, host, loopback or path.
pub(crate) fn normalize_address(input: &str) -> Result<String, PhoneAccessError> {
    let refuse = PhoneAccessError::InvalidAddress;
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(refuse("empty"));
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let url = reqwest::Url::parse(&with_scheme).map_err(|_| refuse("host"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(refuse("scheme"));
    }
    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or(refuse("host"))?;
    if is_loopback(host) {
        return Err(refuse("loopback"));
    }
    if !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
        return Err(refuse("path"));
    }
    Ok(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::test_phone_fake::PhoneFake;

    #[tokio::test]
    async fn phone_route_round_trips_every_kind_with_mode_0600() {
        let fake = PhoneFake::new();
        let config = fake.config();
        assert_eq!(load_phone_route(&config).await, Ok(PhoneRoute::NotSet));
        for route in [
            PhoneRoute::Address {
                origin: "https://mac.tail1234.ts.net".to_owned(),
            },
            PhoneRoute::T3Connect {
                last_origin: Some("https://mac.tail1234.ts.net".to_owned()),
            },
            PhoneRoute::T3Connect { last_origin: None },
        ] {
            let path = config.phone_route_path();
            let _ = std::fs::remove_file(&path);
            let saved = save_phone_route(&config, route.clone()).await.unwrap();
            assert_eq!(saved, route);
            assert_eq!(load_phone_route(&config).await, Ok(route));
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[tokio::test]
    async fn phone_route_switching_to_t3_connect_and_back_keeps_the_address() {
        let fake = PhoneFake::new();
        let config = fake.config();
        let address = PhoneRoute::Address {
            origin: "https://mac.tail1234.ts.net".to_owned(),
        };
        save_phone_route(&config, address.clone()).await.unwrap();
        let connect = save_phone_route(&config, PhoneRoute::T3Connect { last_origin: None })
            .await
            .unwrap();
        assert_eq!(
            connect,
            PhoneRoute::T3Connect {
                last_origin: Some("https://mac.tail1234.ts.net".to_owned())
            }
        );
        let text = std::fs::read_to_string(config.phone_route_path()).unwrap();
        assert_eq!(
            text,
            r#"{"kind":"t3Connect","lastOrigin":"https://mac.tail1234.ts.net"}"#
        );
        let PhoneRoute::T3Connect {
            last_origin: Some(origin),
        } = connect
        else {
            unreachable!()
        };
        let back = save_phone_route(&config, PhoneRoute::Address { origin })
            .await
            .unwrap();
        assert_eq!(back, address);
    }

    #[tokio::test]
    async fn phone_route_an_unparsable_file_is_route_unreadable() {
        let fake = PhoneFake::new();
        let config = fake.config();
        let path = config.phone_route_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{").unwrap();
        assert_eq!(
            load_phone_route(&config).await,
            Err(PhoneAccessError::RouteUnreadable)
        );
        let origin = "https://h.example".to_owned();
        save_phone_route(&config, PhoneRoute::Address { origin })
            .await
            .unwrap();
        assert!(load_phone_route(&config).await.is_ok());
    }

    #[test]
    fn phone_route_refuses_each_unusable_address_with_its_reason() {
        for (input, why) in [
            ("", "empty"),
            ("   ", "empty"),
            ("localhost:47830", "loopback"),
            ("http://127.0.0.1", "loopback"),
            ("https://127.4.5.6:8443", "loopback"),
            ("http://[::1]:80", "loopback"),
            ("ftp://x", "scheme"),
            ("https://", "host"),
            ("https://x/pair", "path"),
            ("x.ts.net?y=1", "path"),
            ("https://x.ts.net/#frag", "path"),
        ] {
            assert_eq!(
                normalize_address(input),
                Err(PhoneAccessError::InvalidAddress(why)),
                "{input:?}"
            );
            assert_eq!(
                PhoneAccessError::InvalidAddress(why).code(),
                format!("invalidAddress.{why}")
            );
        }
    }

    #[test]
    fn phone_route_normalizes_to_scheme_host_and_port() {
        for (input, expected) in [
            ("mac.tail1234.ts.net", "https://mac.tail1234.ts.net"),
            (
                " https://mac.tail1234.ts.net:8443/ ",
                "https://mac.tail1234.ts.net:8443",
            ),
            ("http://192.168.1.20:47830", "http://192.168.1.20:47830"),
            ("https://Mac.Example:443", "https://mac.example"),
        ] {
            assert_eq!(normalize_address(input).as_deref(), Ok(expected), "{input}");
        }
    }
}
