//! What the Settings Phone section receives over IPC, in camelCase. No shape
//! has a field that could hold a credential, a token or a pairing URL: the
//! pairing link reaches the page only as its QR image.

use serde::Serialize;
use ticketry_chat_host::{
    ChatHostStatus, PhoneAddressCheck, PhoneDevice, PhonePairing, PhoneRoute, T3ConnectStatus,
    PHONE_APP_PIN,
};

/// Everything the Phone section shows, read on demand.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneOverview {
    pub(crate) host: ChatHostStatus,
    pub(crate) route: PhoneRoute,
    pub(crate) route_error: Option<String>,
    pub(crate) address_check: Option<PhoneAddressCheck>,
    pub(crate) connect: Option<T3ConnectStatus>,
    pub(crate) connect_error: Option<String>,
    /// A T3 Connect refresh is running; `phone-connect-status` follows.
    pub(crate) connect_checking: bool,
    pub(crate) devices: Option<Vec<PhoneDeviceView>>,
    pub(crate) devices_error: Option<String>,
    pub(crate) sidecar_port: u16,
    pub(crate) tailscale: TailscaleGuide,
    pub(crate) connect_guide: ConnectGuide,
    pub(crate) phone_app: PhoneAppView,
}

/// The Tailscale Serve commands for this sidecar's own port.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TailscaleGuide {
    pub(crate) command: String,
    pub(crate) remove_command: String,
    pub(crate) alternate_command: String,
    pub(crate) alternate_remove_command: String,
}

impl TailscaleGuide {
    pub(crate) fn for_port(port: u16) -> Self {
        let serve =
            |https: u16| format!("tailscale serve --https={https} --bg http://127.0.0.1:{port}");
        let remove = |https: u16| format!("tailscale serve --https={https} --set-path=/ off");
        Self {
            command: serve(443),
            remove_command: remove(443),
            alternate_command: serve(8443),
            alternate_remove_command: remove(8443),
        }
    }
}

/// The pinned executable and T3 home the T3 Connect steps name.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectGuide {
    pub(crate) executable: String,
    pub(crate) t3_home: String,
}

/// The phone app check made for the server pin.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneAppView {
    pub(crate) protocol: u32,
    pub(crate) checked_for_server: &'static str,
}

impl PhoneAppView {
    pub(crate) fn pinned() -> Self {
        Self {
            protocol: PHONE_APP_PIN.protocol,
            checked_for_server: PHONE_APP_PIN.checked_for_server,
        }
    }
}

/// A minted code: its id, expiry and QR image. No `Debug`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhonePairingView {
    pub(crate) id: String,
    pub(crate) expires_at: String,
    pub(crate) qr_image: String,
}

impl From<PhonePairing> for PhonePairingView {
    fn from(pairing: PhonePairing) -> Self {
        Self {
            id: pairing.id().to_owned(),
            expires_at: pairing.expires_at().to_owned(),
            qr_image: pairing.qr_image().to_owned(),
        }
    }
}

/// One paired phone.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneDeviceView {
    pub(crate) session_id: String,
    pub(crate) device_type: Option<String>,
    pub(crate) os: Option<String>,
    pub(crate) browser: Option<String>,
    pub(crate) issued_at: Option<String>,
    pub(crate) last_connected_at: Option<String>,
    pub(crate) expires_at: Option<String>,
}

impl From<PhoneDevice> for PhoneDeviceView {
    fn from(device: PhoneDevice) -> Self {
        Self {
            session_id: device.session_id,
            device_type: device.device_type,
            os: device.os,
            browser: device.browser,
            issued_at: device.issued_at,
            last_connected_at: device.last_connected_at,
            expires_at: device.expires_at,
        }
    }
}

pub(crate) fn device_views(devices: Vec<PhoneDevice>) -> Vec<PhoneDeviceView> {
    devices.into_iter().map(PhoneDeviceView::from).collect()
}

/// Where a shown code stands: open, paired, withdrawn or expired. Paired and
/// expired carry the device list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhonePairingCheck {
    pub(crate) state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) devices: Option<Vec<PhoneDeviceView>>,
}

/// A revoke's outcome, revoked or alreadyGone, and the list after it (absent
/// when the list could not be read).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhoneRevokeView {
    pub(crate) outcome: &'static str,
    pub(crate) devices: Option<Vec<PhoneDeviceView>>,
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn keys(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    found.push(key.clone());
                    keys(inner, found);
                }
            }
            Value::Array(items) => items.iter().for_each(|item| keys(item, found)),
            _ => {}
        }
    }

    fn device() -> PhoneDeviceView {
        PhoneDeviceView {
            session_id: "s".into(),
            device_type: Some("mobile".into()),
            os: Some("iOS".into()),
            browser: None,
            issued_at: Some("2026-12-08T09:00:00Z".into()),
            last_connected_at: None,
            expires_at: None,
        }
    }

    #[test]
    fn phone_payloads_have_no_credential_shaped_key() {
        let payloads = [
            serde_json::to_value(PhoneOverview {
                host: ChatHostStatus::Ready,
                route: PhoneRoute::T3Connect {
                    last_origin: Some("https://h.example".into()),
                },
                route_error: None,
                address_check: Some(PhoneAddressCheck::ProtocolDiffers { found: 3 }),
                connect: Some(T3ConnectStatus {
                    authenticated: true,
                    linked: true,
                    revoked: false,
                    reachable: None,
                }),
                connect_error: None,
                connect_checking: false,
                devices: Some(vec![device()]),
                devices_error: None,
                sidecar_port: 47999,
                tailscale: TailscaleGuide::for_port(47999),
                connect_guide: ConnectGuide {
                    executable: "/x/t3".into(),
                    t3_home: "/x/home".into(),
                },
                phone_app: PhoneAppView::pinned(),
            })
            .unwrap(),
            serde_json::to_value(PhonePairingView {
                id: "p".into(),
                expires_at: "e".into(),
                qr_image: "data:image/svg+xml;charset=utf-8,x".into(),
            })
            .unwrap(),
            serde_json::to_value(PhonePairingCheck {
                state: "paired",
                devices: Some(vec![device()]),
            })
            .unwrap(),
            serde_json::to_value(PhoneRevokeView {
                outcome: "revoked",
                devices: Some(vec![device()]),
            })
            .unwrap(),
        ];
        for payload in &payloads {
            let mut found = Vec::new();
            keys(payload, &mut found);
            for key in found {
                let lower = key.to_ascii_lowercase();
                for word in ["credential", "token", "pairurl", "secret"] {
                    assert!(!lower.contains(word), "{key} in {payload}");
                }
            }
        }
        let pairing = &payloads[1];
        let mut pairing_keys: Vec<_> = pairing.as_object().unwrap().keys().collect();
        pairing_keys.sort();
        assert_eq!(pairing_keys, ["expiresAt", "id", "qrImage"]);
        assert_eq!(
            payloads[0]["phoneApp"],
            json!({"protocol": 2, "checkedForServer": "0.1.14"})
        );
        assert_eq!(
            payloads[0]["route"],
            json!({"kind": "t3Connect", "lastOrigin": "https://h.example"})
        );
    }

    #[test]
    fn phone_payloads_tailscale_guide_uses_the_sidecar_port_with_both_removals() {
        assert_eq!(
            TailscaleGuide::for_port(47999),
            TailscaleGuide {
                command: "tailscale serve --https=443 --bg http://127.0.0.1:47999".into(),
                remove_command: "tailscale serve --https=443 --set-path=/ off".into(),
                alternate_command: "tailscale serve --https=8443 --bg http://127.0.0.1:47999"
                    .into(),
                alternate_remove_command: "tailscale serve --https=8443 --set-path=/ off".into(),
            }
        );
    }

    #[test]
    fn phone_payloads_a_check_without_devices_omits_them() {
        let open = serde_json::to_value(PhonePairingCheck {
            state: "open",
            devices: None,
        })
        .unwrap();
        assert_eq!(open, json!({"state": "open"}));
    }
}
