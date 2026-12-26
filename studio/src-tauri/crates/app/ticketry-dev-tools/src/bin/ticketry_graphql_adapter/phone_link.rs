//! Browser development's phone link. `TICKETRY_PHONE_LINK=1` turns it on and
//! prints a pairing code; `TICKETRY_PHONE_LINK_CODE` pins one that never
//! expires, so a test can pair without reading this process's output.

use std::path::Path;

use ticketry_phone_link::{PhoneLinkConfig, PhoneLinkHost, PhoneLinkService, PHONE_LINK_PORT};

#[derive(Debug, Eq, PartialEq)]
struct Requested {
    port: u16,
    fixed_code: Option<String>,
}

/// What the environment asks for, or nothing when the link is not wanted.
fn requested(variable: impl Fn(&str) -> Option<String>) -> Result<Option<Requested>, String> {
    if variable("TICKETRY_PHONE_LINK").as_deref() != Some("1") {
        return Ok(None);
    }
    let port = match variable("TICKETRY_PHONE_LINK_PORT") {
        None => PHONE_LINK_PORT,
        Some(port) => port.parse().map_err(|_| {
            "TICKETRY_PHONE_LINK_PORT must be a port between 0 and 65535".to_owned()
        })?,
    };
    Ok(Some(Requested {
        port,
        fixed_code: variable("TICKETRY_PHONE_LINK_CODE").filter(|code| !code.trim().is_empty()),
    }))
}

/// Opens the link when the environment asks for one.
pub(super) async fn start(
    data_directory: &Path,
    host: PhoneLinkHost,
) -> Result<Option<PhoneLinkService>, String> {
    let Some(Requested { port, fixed_code }) = requested(|name| std::env::var(name).ok())? else {
        return Ok(None);
    };
    let link = PhoneLinkService::start(
        PhoneLinkConfig {
            data_directory: data_directory.to_owned(),
            port,
            mac_name: "Development Mac".to_owned(),
            app_version: "development".to_owned(),
            edition: ticketry_edition::EDITION.name().to_owned(),
            fixed_code: fixed_code.clone(),
        },
        host,
    )
    .await;
    let status = link.set_enabled(true).await?;
    if let Some(problem) = status.problem {
        eprintln!("{problem}");
        return Ok(Some(link));
    }
    let code = match fixed_code {
        Some(code) => code,
        None => link.create_code()?.code,
    };
    eprintln!("Phone link listening on {}", status.address);
    eprintln!("Phone link pairing code: {code}");
    Ok(Some(link))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(set: &'static [(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            set.iter()
                .find(|(set, _)| *set == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn the_link_is_off_unless_asked_for() {
        assert_eq!(requested(environment(&[])), Ok(None));
        assert_eq!(
            requested(environment(&[
                ("TICKETRY_PHONE_LINK", "0"),
                ("TICKETRY_PHONE_LINK_PORT", "nonsense"),
            ])),
            Ok(None)
        );
    }

    #[test]
    fn the_port_and_code_can_be_chosen() {
        assert_eq!(
            requested(environment(&[("TICKETRY_PHONE_LINK", "1")])),
            Ok(Some(Requested {
                port: 45210,
                fixed_code: None
            }))
        );
        assert_eq!(
            requested(environment(&[
                ("TICKETRY_PHONE_LINK", "1"),
                ("TICKETRY_PHONE_LINK_PORT", "46000"),
                ("TICKETRY_PHONE_LINK_CODE", "TEST-CODE"),
            ])),
            Ok(Some(Requested {
                port: 46000,
                fixed_code: Some("TEST-CODE".to_owned())
            }))
        );
        assert!(requested(environment(&[
            ("TICKETRY_PHONE_LINK", "1"),
            ("TICKETRY_PHONE_LINK_PORT", "70000"),
        ]))
        .is_err());
    }
}
