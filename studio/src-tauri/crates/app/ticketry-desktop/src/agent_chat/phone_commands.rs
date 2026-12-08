//! The Settings Phone section's six commands.
//!
//! Each refuses any caller but Ticketry's main page, then needs the supervised
//! chat host: with none it answers `noChatHost.<reason>`, the reason startup
//! recorded. Reading and saving the route work in every host state; minting,
//! checking a code and revoking a phone need a Ready host. Every failure
//! crosses IPC as a code: `PhoneAccessError::code()`, `hostNotReady`,
//! `routeIsT3Connect`, `pairingCancelled` or `noChatHost.<reason>` (`attached`
//! in an attached launch, before any host is looked up). No command
//! takes or returns a credential or a pairing URL.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use tauri::{AppHandle, Manager, Runtime, Webview};
use ticketry_chat_host::{
    ChatHostStatus, ChatHostSupervisor, PhoneAccess, PhoneAddressCheck, PhoneRoute,
};

use super::phone_connect_cache::{connect_for_read, ConnectView};
use super::phone_pairing_slot::{OutstandingLink, PhonePairingSlot, SlotFinish};
use super::phone_payloads::{
    device_views, ConnectGuide, PhoneAppView, PhoneOverview, PhonePairingCheck, PhonePairingView,
    PhoneRevokeView, TailscaleGuide,
};
use crate::desktop::attached_chat_host::is_attached_launch;
use crate::desktop::chat_host_runtime::chat_host_absence;
use crate::desktop::main_webview::require_main_webview;
use crate::desktop::service_state::DesktopServiceState;

const PHONE_REFUSAL: &str = "phone commands are restricted to Ticketry's main web view";
const HOST_NOT_READY: &str = "hostNotReady";
/// The lifetime `auth pairing create --ttl 5m` gives a link.
const LINK_LIFETIME: chrono::Duration = chrono::Duration::minutes(5);

/// The supervisor, or `noChatHost.<reason>`. An attached launch answers
/// `noChatHost.attached` first (plan D18): the phone pairs with the user's
/// own T3 Code, so no command touches that server.
fn supervisor<R: Runtime>(app: &AppHandle<R>) -> Result<Arc<ChatHostSupervisor>, String> {
    let state = app
        .try_state::<DesktopServiceState>()
        .ok_or_else(|| "noChatHost.notStarted".to_owned())?;
    if is_attached_launch(&state) {
        return Err("noChatHost.attached".to_owned());
    }
    let running = state
        .chat_host
        .lock()
        .expect("chat host lock poisoned")
        .clone();
    running.ok_or_else(|| format!("noChatHost.{}", chat_host_absence(&state)))
}

/// The supervisor's phone access when its host is Ready.
fn ready_access<R: Runtime>(app: &AppHandle<R>) -> Result<PhoneAccess, String> {
    let supervisor = supervisor(app)?;
    if supervisor.status() != ChatHostStatus::Ready {
        return Err(HOST_NOT_READY.to_owned());
    }
    Ok(supervisor.phone_access())
}

/// Withdraws `id` in the background; the link lapses in 5 minutes anyway.
fn spawn_withdraw(access: PhoneAccess, id: String) {
    tauri::async_runtime::spawn(async move {
        let _ = access.withdraw_pairing(&id).await;
    });
}

async fn overview<R: Runtime>(
    app: &AppHandle<R>,
    supervisor: &ChatHostSupervisor,
) -> PhoneOverview {
    let access = supervisor.phone_access();
    let host = supervisor.status();
    let ready = host == ChatHostStatus::Ready;
    let (route, route_error) = match access.load_route().await {
        Ok(route) => (route, None),
        Err(error) => (PhoneRoute::NotSet, Some(error.code())),
    };
    let address_check = match (&route, ready) {
        (PhoneRoute::Address { origin }, true) => access.check_address(origin).await.ok(),
        _ => None,
    };
    // Never waits on `connect status`: the cached result, and a refresh.
    let connect = match (&route, ready) {
        (PhoneRoute::T3Connect { .. }, true) => connect_for_read(app, &access),
        _ => ConnectView::default(),
    };
    let (devices, devices_error) = if ready {
        match access.list_devices().await {
            Ok(devices) => (Some(device_views(devices)), None),
            Err(error) => (None, Some(error.code())),
        }
    } else {
        (None, None)
    };
    let (executable, t3_home) = access.cli_hint();
    let port = supervisor.config().port();
    PhoneOverview {
        host,
        route,
        route_error,
        address_check,
        connect: connect.connect,
        connect_error: connect.connect_error,
        connect_checking: connect.checking,
        devices,
        devices_error,
        sidecar_port: port,
        tailscale: TailscaleGuide::for_port(port),
        connect_guide: ConnectGuide {
            executable: executable.to_string_lossy().into_owned(),
            t3_home: t3_home.to_string_lossy().into_owned(),
        },
        phone_app: PhoneAppView::pinned(),
    }
}

/// The host, the route and, when Ready, the address check or T3 Connect
/// status and the paired phones.
#[tauri::command]
pub(crate) async fn phone_access_read<R: Runtime>(
    webview: Webview<R>,
) -> Result<PhoneOverview, String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let app = webview.app_handle();
    let supervisor = supervisor(app)?;
    Ok(overview(app, &supervisor).await)
}

/// Saves the route in any host state, withdrawing a shown code first, and
/// answers the overview after it.
#[tauri::command]
pub(crate) async fn phone_access_save_route<R: Runtime>(
    webview: Webview<R>,
    route: PhoneRoute,
) -> Result<PhoneOverview, String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let app = webview.app_handle();
    let supervisor = supervisor(app)?;
    let access = supervisor.phone_access();
    if let Some(id) = app
        .try_state::<PhonePairingSlot>()
        .and_then(|slot| slot.reset_for_reload())
    {
        spawn_withdraw(access.clone(), id);
    }
    access
        .save_route(route)
        .await
        .map_err(|error| error.code())?;
    Ok(overview(app, &supervisor).await)
}

/// Mints a code for the saved address, withdrawing the previous one first.
#[tauri::command]
pub(crate) async fn phone_pairing_create<R: Runtime>(
    webview: Webview<R>,
) -> Result<PhonePairingView, String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let app = webview.app_handle();
    let access = ready_access(app)?;
    let origin = match access.load_route().await.map_err(|error| error.code())? {
        PhoneRoute::Address { origin } => origin,
        PhoneRoute::T3Connect { .. } => return Err("routeIsT3Connect".to_owned()),
        PhoneRoute::NotSet => return Err("addressMissing".to_owned()),
    };
    match access
        .check_address(&origin)
        .await
        .map_err(|error| error.code())?
    {
        PhoneAddressCheck::Reaches | PhoneAddressCheck::Unreachable => {}
        PhoneAddressCheck::OtherServer
        | PhoneAddressCheck::NotT3
        | PhoneAddressCheck::ProtocolDiffers { .. } => return Err("addressNotUsable".to_owned()),
    }
    let slot = app.state::<PhonePairingSlot>();
    let (previous, generation) = slot.begin_create();
    if let Some(previous) = previous {
        let _ = access.withdraw_pairing(&previous).await;
    }
    let pairing = access
        .mint_pairing(&origin)
        .await
        .map_err(|error| error.code())?;
    let expires_at = DateTime::parse_from_rfc3339(pairing.expires_at())
        .map(|at| at.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now() + LINK_LIFETIME);
    let link = OutstandingLink {
        id: pairing.id().to_owned(),
        minted_at: expires_at - LINK_LIFETIME,
        expires_at,
    };
    if let SlotFinish::Stale(link) = slot.finish_create(link, generation) {
        let _ = access.withdraw_pairing(&link.id).await;
        return Err("pairingCancelled".to_owned());
    }
    Ok(pairing.into())
}

/// Where the shown code `id` stands. Paired when a phone session was issued
/// at or after it was minted, whatever its expiry.
#[tauri::command]
pub(crate) async fn phone_pairing_check<R: Runtime>(
    webview: Webview<R>,
    id: String,
) -> Result<PhonePairingCheck, String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let app = webview.app_handle();
    let access = ready_access(app)?;
    let slot = app.state::<PhonePairingSlot>();
    let Some(link) = slot.outstanding(&id) else {
        return Ok(PhonePairingCheck {
            state: "withdrawn",
            devices: None,
        });
    };
    if access
        .pairing_still_open(&id)
        .await
        .map_err(|error| error.code())?
    {
        return Ok(PhonePairingCheck {
            state: "open",
            devices: None,
        });
    }
    let devices = access.list_devices().await.map_err(|error| error.code())?;
    slot.take_if(&id);
    let paired = devices.iter().any(|device| {
        device
            .issued_at
            .as_deref()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
            .is_some_and(|at| at.with_timezone(&Utc) >= link.minted_at)
    });
    let state = if paired {
        "paired"
    } else if Utc::now() >= link.expires_at {
        "expired"
    } else {
        return Ok(PhonePairingCheck {
            state: "withdrawn",
            devices: None,
        });
    };
    Ok(PhonePairingCheck {
        state,
        devices: Some(device_views(devices)),
    })
}

/// Withdraws the shown code `id`; any other id is a no-op.
#[tauri::command]
pub(crate) async fn phone_pairing_withdraw<R: Runtime>(
    webview: Webview<R>,
    id: String,
) -> Result<(), String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let app = webview.app_handle();
    let supervisor = supervisor(app)?;
    let taken = app
        .try_state::<PhonePairingSlot>()
        .and_then(|slot| slot.take_if(&id));
    if let Some(link) = taken {
        let _ = supervisor.phone_access().withdraw_pairing(&link.id).await;
    }
    Ok(())
}

/// Revokes one paired phone: `revoked`, or `alreadyGone` when it is no
/// longer listed, with the list after it.
#[tauri::command]
pub(crate) async fn phone_device_revoke<R: Runtime>(
    webview: Webview<R>,
    session_id: String,
) -> Result<PhoneRevokeView, String> {
    require_main_webview(&webview, PHONE_REFUSAL)?;
    let access = ready_access(webview.app_handle())?;
    let revoked = access
        .revoke_device(&session_id)
        .await
        .map_err(|error| error.code())?;
    let devices = access.list_devices().await.ok().map(device_views);
    Ok(PhoneRevokeView {
        outcome: if revoked { "revoked" } else { "alreadyGone" },
        devices,
    })
}

#[cfg(test)]
#[path = "phone_commands_tests.rs"]
mod tests;
