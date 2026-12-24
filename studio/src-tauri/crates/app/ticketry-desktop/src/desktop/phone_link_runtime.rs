//! The phone link's startup and joined shutdown.
//!
//! Every build starts it and it listens only once someone has turned it on.
//! It starts beside the open window: reading this Mac's name takes a moment
//! and nothing on screen waits for it.

use std::path::PathBuf;
use std::sync::{atomic::Ordering, Arc};

use tauri::Manager;
use ticketry_phone_link::{PhoneLinkConfig, PhoneLinkHost, PhoneLinkService};

use super::service_state::DesktopServiceState;

pub(crate) fn start_phone_link(
    application: &tauri::AppHandle,
    data_directory: PathBuf,
    host: PhoneLinkHost,
) {
    let application = application.clone();
    tauri::async_runtime::spawn(async move {
        let config = PhoneLinkConfig {
            data_directory,
            port: super::environment::phone_link_port(),
            mac_name: super::board_sharing_commands::local_computer_name()
                .await
                .unwrap_or_else(|_| "Mac".to_owned()),
            app_version: application.package_info().version.to_string(),
            edition: ticketry_edition::EDITION.name().to_owned(),
            fixed_code: None,
        };
        let link = Arc::new(PhoneLinkService::start(config, host).await);
        let state = application.state::<DesktopServiceState>();
        if !install(&state, link.clone()) {
            link.shutdown().await;
        }
    });
}

/// False when the application is already stopping, so nobody would stop it.
fn install(state: &DesktopServiceState, link: Arc<PhoneLinkService>) -> bool {
    let mut installed = state.phone_link.lock().expect("phone link lock poisoned");
    if state.stopping.load(Ordering::Acquire) {
        return false;
    }
    *installed = Some(link);
    true
}

/// The link the Settings commands act on.
pub(super) fn phone_link(state: &DesktopServiceState) -> Result<Arc<PhoneLinkService>, String> {
    state
        .phone_link
        .lock()
        .expect("phone link lock poisoned")
        .clone()
        .ok_or_else(|| "The phone link is not ready yet. Try again in a moment.".to_owned())
}

pub(crate) fn stop_phone_link(state: &DesktopServiceState) {
    let link = state
        .phone_link
        .lock()
        .expect("phone link lock poisoned")
        .take();
    if let Some(link) = link {
        tauri::async_runtime::block_on(link.shutdown());
    }
}
