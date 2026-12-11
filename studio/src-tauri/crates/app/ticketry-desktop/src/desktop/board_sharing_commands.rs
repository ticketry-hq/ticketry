//! Local, confirmed Board Settings operations. Removing another Mac has no
//! command here: the GraphQL `remove_board_mac` exception is its one write
//! path, and the next sync round enforces the removal.

use tauri::{Manager, Runtime, State, Webview};

use super::{
    data_directory::DesktopDataDirectoryOwnership, launch_runtime::DesktopLaunchRuntime,
    main_webview::require_main_webview,
};

#[tauri::command]
pub(crate) async fn desktop_activate_board_sharing<R: Runtime>(
    webview: Webview<R>,
    launch: State<'_, DesktopLaunchRuntime>,
    name: String,
    accepts_remote_launches: Option<bool>,
) -> Result<(), String> {
    require_owned_installation(&webview)?;
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    {
        use tauri::Emitter;
        let app = webview.app_handle();
        let state = app.state::<super::service_state::DesktopServiceState>();
        let _device_edit = state
            .chat_device_edit
            .try_lock()
            .map_err(|_| "Wait for the current Chat devices change, then try again.".to_owned())?;
        let (host, _) = super::board_readiness::selected_local_host(app)
            .map_err(|_| "Select this Mac’s ready My T3 Code connection first.".to_owned())?;
        let facts = host
            .linked_peer_readiness()
            .await
            .map_err(|error| error.to_string())?;
        if !super::board_readiness::local_facts_support_activation(facts) {
            return Err("Verify Linked environments and pairing permissions in My T3 Code before turning sharing on.".to_owned());
        }
        let mac_name = local_computer_name().await?;
        ticketry_work_management::activate_board_sharing_with_consent(
            launch.commands()?,
            &mac_name,
            ticketry_settings::BoardPersonChoice::new_person(name),
            accepts_remote_launches,
        )
        .await
        .map_err(|error| error.to_string())?;
        let _ = app.emit(super::board_readiness::BOARD_MEMBERSHIP_CHANGED, ());
        Ok(())
    }
    #[cfg(not(all(target_os = "macos", feature = "agent-chat")))]
    {
        let _ = (launch, name, accepts_remote_launches);
        Err("Board activation requires My T3 Code on this Mac.".to_owned())
    }
}

pub(super) fn require_owned_installation<R: Runtime>(webview: &Webview<R>) -> Result<(), String> {
    require_main_webview(
        webview,
        "Board sharing is restricted to Ticketry’s main web view",
    )?;
    let ownership = webview.state::<DesktopDataDirectoryOwnership>();
    if ownership
        .guard
        .lock()
        .expect("data-directory lock poisoned")
        .is_none()
    {
        return Err(
            "Board sharing requires this Ticketry installation’s local data directory.".to_owned(),
        );
    }
    Ok(())
}

#[cfg(all(target_os = "macos", feature = "agent-chat"))]
pub(super) async fn local_computer_name() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        for (program, args) in [
            ("/usr/sbin/scutil", &["--get", "ComputerName"][..]),
            ("/bin/hostname", &["-s"][..]),
        ] {
            let Ok(output) = std::process::Command::new(program).args(args).output() else {
                continue;
            };
            if output.status.success() {
                if let Ok(name) = String::from_utf8(output.stdout) {
                    if let Ok(name) = ticketry_settings::checked_board_name(&name) {
                        return Ok(name);
                    }
                }
            }
        }
        Err("Ticketry couldn’t read this Mac’s computer name.".to_owned())
    })
    .await
    .map_err(|error| error.to_string())?
}
