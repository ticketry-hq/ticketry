//! Settings' four commands for the phone link: read it, turn it on or off,
//! mint a pairing code and remove a phone.

use tauri::{Runtime, State, Webview};
use ticketry_phone_link::{PairingCode, PhoneLinkStatus};

use super::{
    main_webview::require_main_webview, phone_link_runtime::phone_link,
    service_state::DesktopServiceState,
};

const REFUSAL: &str = "the phone link is restricted to the local main window";

#[tauri::command]
pub(crate) async fn phone_link_status<R: Runtime>(
    webview: Webview<R>,
    services: State<'_, DesktopServiceState>,
) -> Result<PhoneLinkStatus, String> {
    require_main_webview(&webview, REFUSAL)?;
    Ok(phone_link(&services)?.status())
}

#[tauri::command]
pub(crate) async fn phone_link_set_enabled<R: Runtime>(
    webview: Webview<R>,
    services: State<'_, DesktopServiceState>,
    enabled: bool,
) -> Result<PhoneLinkStatus, String> {
    require_main_webview(&webview, REFUSAL)?;
    phone_link(&services)?.set_enabled(enabled).await
}

#[tauri::command]
pub(crate) async fn phone_link_create_code<R: Runtime>(
    webview: Webview<R>,
    services: State<'_, DesktopServiceState>,
) -> Result<PairingCode, String> {
    require_main_webview(&webview, REFUSAL)?;
    phone_link(&services)?.create_code()
}

#[tauri::command]
pub(crate) async fn phone_link_remove_device<R: Runtime>(
    webview: Webview<R>,
    services: State<'_, DesktopServiceState>,
    device_id: String,
) -> Result<PhoneLinkStatus, String> {
    require_main_webview(&webview, REFUSAL)?;
    phone_link(&services)?.remove_device(&device_id)
}

#[cfg(test)]
#[path = "phone_link_commands_tests.rs"]
mod tests;
