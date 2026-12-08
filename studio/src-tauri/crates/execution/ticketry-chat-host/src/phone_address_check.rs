//! Whether the saved address reaches this chat host, checked from this Mac.
//!
//! The check reads this sidecar's own descriptor first; when that cannot be
//! read the host is not serving and the address is not probed. The address is
//! then probed the way `t3 pair` checks a pairing base URL: one GET of the
//! environment descriptor that follows no redirect. A gateway error or a
//! failed connection is only a warning, because a host often cannot reach its
//! own MagicDNS name. The check proves this Mac reaches the host through the
//! address, not that the phone can.

use std::time::Duration;

use serde::Serialize;

use crate::host_config::ChatHostConfig;
use crate::phone_access::PhoneAccessError;
use crate::pin::{fetch_environment, EnvironmentDescriptor};

const ADDRESS_CHECK_TIMEOUT: Duration = Duration::from_secs(5);
const DESCRIPTOR_PATH: &str = "/.well-known/t3/environment";

/// What the address answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "camelCase")]
pub enum PhoneAddressCheck {
    /// This chat host, at the pinned protocol.
    Reaches,
    /// Another T3 server.
    OtherServer,
    /// Something that is not a T3 server, a redirect included.
    NotT3,
    /// Nothing answered, or a gateway error. A warning, not a block.
    Unreachable,
    /// This chat host, at another protocol.
    ProtocolDiffers { found: u32 },
}

enum ProbeOutcome {
    Transport,
    Status(u16),
    NotDescriptor,
    Descriptor(EnvironmentDescriptor),
}

/// Checks `origin` against this sidecar's own descriptor.
pub(crate) async fn check_phone_address(
    config: &ChatHostConfig,
    origin: &str,
) -> Result<PhoneAddressCheck, PhoneAccessError> {
    let own = fetch_environment(&config.origin(), ADDRESS_CHECK_TIMEOUT)
        .await
        .ok_or(PhoneAccessError::HostNotServing)?;
    Ok(verdict(&own, probe_descriptor(origin).await))
}

fn verdict(own: &EnvironmentDescriptor, outcome: ProbeOutcome) -> PhoneAddressCheck {
    match outcome {
        ProbeOutcome::Transport | ProbeOutcome::Status(502..=504) => PhoneAddressCheck::Unreachable,
        ProbeOutcome::Status(_) | ProbeOutcome::NotDescriptor => PhoneAddressCheck::NotT3,
        ProbeOutcome::Descriptor(found) if found.environment_id != own.environment_id => {
            PhoneAddressCheck::OtherServer
        }
        ProbeOutcome::Descriptor(found)
            if found.orchestration_protocol_version != own.orchestration_protocol_version =>
        {
            PhoneAddressCheck::ProtocolDiffers {
                found: found.orchestration_protocol_version,
            }
        }
        ProbeOutcome::Descriptor(_) => PhoneAddressCheck::Reaches,
    }
}

async fn probe_descriptor(origin: &str) -> ProbeOutcome {
    let Ok(client) = reqwest::Client::builder()
        .timeout(ADDRESS_CHECK_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return ProbeOutcome::Transport;
    };
    let url = format!("{}{DESCRIPTOR_PATH}", origin.trim_end_matches('/'));
    let Ok(response) = client.get(url).send().await else {
        return ProbeOutcome::Transport;
    };
    let status = response.status();
    if !status.is_success() {
        return ProbeOutcome::Status(status.as_u16());
    }
    let Ok(body) = response.bytes().await else {
        return ProbeOutcome::Transport;
    };
    match serde_json::from_slice::<EnvironmentDescriptor>(&body) {
        Ok(descriptor) => ProbeOutcome::Descriptor(descriptor),
        Err(_) => ProbeOutcome::NotDescriptor,
    }
}

#[cfg(test)]
#[path = "phone_address_check_tests.rs"]
mod tests;
