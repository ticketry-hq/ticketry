//! Apply the host's background setting to native window and login lifecycle.

use std::{
    fs,
    path::Path,
    sync::{Mutex, atomic::Ordering},
    time::Duration,
};

use tauri::{Emitter, Manager};

use super::{
    background_login, data_directory::DesktopDataDirectoryOwnership,
    launch_runtime::DesktopLaunchRuntime, lifecycle::MAIN_WINDOW_LABEL,
    service_state::DesktopServiceState,
};

const WINDOW_RESTART_MARKER: &str = "app-update-window.json";
const RESTART_MARKER_MAX_AGE: Duration = Duration::from_secs(120);
const BACKGROUND_SETTING_EVENT: &str = "desktop-background-setting-changed";
static LOGIN_SERIALIZER: Mutex<()> = Mutex::new(());

pub(crate) fn enabled(application: &tauri::AppHandle) -> bool {
    let runtime = application.state::<DesktopLaunchRuntime>();
    runtime.commands().ok().is_some_and(|database| {
        tauri::async_runtime::block_on(ticketry_settings::load_background_setting(database))
            .unwrap_or(false)
    })
}

pub(crate) fn start_preference_observer(application: &tauri::AppHandle) {
    let Ok(database) = application
        .state::<DesktopLaunchRuntime>()
        .commands()
        .cloned()
    else {
        return;
    };
    let application = application.clone();
    let mut changes = ticketry_settings::watch_background_preference();
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok(enabled) = ticketry_settings::load_background_setting(&database).await {
                let _gate = LOGIN_SERIALIZER
                    .lock()
                    .expect("login registration lock poisoned");
                if application
                    .state::<DesktopServiceState>()
                    .stopping
                    .load(Ordering::Acquire)
                {
                    return;
                }
                let login_error = reconcile_login(&application, enabled);
                let _ = application.emit(
                    BACKGROUND_SETTING_EVENT,
                    serde_json::json!({
                        "enabled": enabled,
                        "loginError": login_error,
                    }),
                );
            }
            if changes.changed().await.is_err() {
                break;
            }
        }
    });
}

pub(crate) fn reconcile_before_exit(application: &tauri::AppHandle) {
    // A user may quit immediately after saving the preference. Finish the
    // latest committed OS change before releasing the installation owner.
    application
        .state::<DesktopServiceState>()
        .stopping
        .store(true, Ordering::Release);
    let ownership = application.state::<DesktopDataDirectoryOwnership>();
    if ownership
        .guard
        .lock()
        .expect("data directory lock poisoned")
        .is_none()
    {
        return;
    }
    let _gate = LOGIN_SERIALIZER
        .lock()
        .expect("login registration lock poisoned");
    if let Ok(database) = application.state::<DesktopLaunchRuntime>().commands() {
        if let Ok(enabled) =
            tauri::async_runtime::block_on(ticketry_settings::load_background_setting(database))
        {
            reconcile_login(application, enabled);
        }
    }
}

fn reconcile_login(application: &tauri::AppHandle, enabled: bool) -> bool {
    match background_login::reconcile(application, enabled) {
        Ok(()) => false,
        Err(error) => {
            eprintln!("Ticketry could not update hidden login registration: {error}");
            true
        }
    }
}

pub(crate) fn starts_hidden(ownership: &DesktopDataDirectoryOwnership) -> bool {
    if ownership.startup_error.is_some()
        || ownership
            .guard
            .lock()
            .expect("data directory lock poisoned")
            .is_none()
    {
        return false;
    }
    let login_argument =
        std::env::args_os().any(|arg| arg == background_login::HIDDEN_LOGIN_ARGUMENT);
    let hide = take_restart_visibility(&ownership.data_directory).unwrap_or(login_argument);
    if !hide {
        return false;
    }
    tauri::async_runtime::block_on(async {
        let database = ticketry_settings::AppSettingRepository::open(
            &ownership.data_directory.join("state.db"),
        )
        .await?;
        Ok::<_, ticketry_settings::SettingsPersistenceError>(
            ticketry_settings::load_background_setting(&database.database()).await?,
        )
    })
    .unwrap_or(false)
}

pub(crate) fn remember_update_visibility(application: &tauri::AppHandle) {
    let ownership = application.state::<DesktopDataDirectoryOwnership>();
    if ownership
        .guard
        .lock()
        .expect("data directory lock poisoned")
        .is_none()
    {
        return;
    }
    let hidden = application
        .get_webview_window(MAIN_WINDOW_LABEL)
        .and_then(|window| window.is_visible().ok())
        .is_some_and(|visible| !visible);
    let path = ownership.data_directory.join(WINDOW_RESTART_MARKER);
    if let Err(error) = ticketry_settings::write_json_atomically(&path, &hidden) {
        eprintln!("Ticketry could not preserve window visibility for the update: {error}");
    }
}

fn take_restart_visibility(data_directory: &Path) -> Option<bool> {
    let path = data_directory.join(WINDOW_RESTART_MARKER);
    let fresh = fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age <= RESTART_MARKER_MAX_AGE);
    let value = fresh
        .then(|| fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok());
    if fs::remove_file(&path).is_err() {
        return None;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_consumes_hidden_or_visible_window_intent_once() {
        let directory = tempfile::tempdir().unwrap();
        for hidden in [true, false] {
            let path = directory.path().join(WINDOW_RESTART_MARKER);
            ticketry_settings::write_json_atomically(&path, &hidden).unwrap();
            assert_eq!(take_restart_visibility(directory.path()), Some(hidden));
            assert_eq!(take_restart_visibility(directory.path()), None);
        }
    }
}
