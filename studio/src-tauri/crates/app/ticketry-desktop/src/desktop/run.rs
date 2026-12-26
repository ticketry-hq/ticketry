//! Builder wiring for the desktop application: managed state, the invoke
//! surface, and the mapping from Tauri run events onto lifecycle actions.

use std::path::Path;

use chrono::Utc;
use tauri::Manager;

use crate::desktop::commands;
use crate::desktop::crash_reports::CrashReportsRuntime;
use crate::desktop::data_directory::data_directory_ownership_for_startup;
use crate::desktop::document_protocol;
use crate::desktop::edition_peripherals;
#[cfg(debug_assertions)]
use crate::desktop::environment::development_panic_abort_requested;
use crate::desktop::environment::{automated_startup_exit_requested, development_log_path};
use crate::desktop::launch_runtime::DesktopLaunchRuntime;
use crate::desktop::lifecycle::{
    DesktopLifecycleAction, DesktopLifecycleEvent, MAIN_WEBVIEW_LABEL, MAIN_WINDOW_LABEL,
    detach_transient_viewers_for_page_load, lifecycle_action, tear_down_before_exit,
};
use crate::desktop::service_state::DesktopServiceState;
use crate::desktop::startup::{initialize_services, startup_plugin};
use crate::desktop::startup_trace::DesktopStartupTrace;
use crate::{agent_chat, app_updates, native_terminal};
use ticketry_terminal::ViewerCommandState;

macro_rules! native_invoke_handler {
    ($($acceptance_command:path),* $(,)?) => {
        tauri::generate_handler![
            commands::desktop_runtime_configuration,
            super::board_readiness::desktop_board_sharing_status,
            super::board_join_commands::desktop_board_join_preview,
            super::board_join_commands::desktop_board_join,
            super::board_launch_command::desktop_launch_on_board_mac,
            super::launch_options_command::desktop_launch_options,
            super::launch_options_command::desktop_waiting_launch,
            super::board_move_command::desktop_board_chat_move_targets,
            super::board_move_command::desktop_move_board_chat,
            super::board_sharing_commands::desktop_activate_board_sharing,
            super::board_leave::desktop_leave_board,
            super::phone_link_commands::phone_link_status,
            super::phone_link_commands::phone_link_set_enabled,
            super::phone_link_commands::phone_link_create_code,
            super::phone_link_commands::phone_link_remove_device,
            commands::desktop_launch_default_coding_agent,
            commands::desktop_append_frontend_log,
            commands::desktop_file_logging_enabled,
            commands::desktop_retry_services,
            commands::desktop_pick_folder,
            commands::directory_trust::desktop_prepare_directory_trust,
            commands::module_repository::desktop_prepare_board_module_folder,
            commands::t3_worktree_adoption::desktop_preview_t3_worktree_adoption,
            commands::t3_worktree_adoption::desktop_adopt_t3_worktree,
            commands::t3_worktree_adoption::desktop_unlink_t3_worktree,
            commands::global_mcp_setup::desktop_apply_global_mcp_setup,
            commands::global_mcp_setup::desktop_check_global_mcp_connections,
            commands::desktop_validate_module_folder,
            commands::desktop_preflight_report,
            commands::desktop_approve_executable_path,
            app_updates::desktop_update_check,
            app_updates::install::desktop_update_download_and_install,
            app_updates::install::desktop_update_restart,
            crate::desktop::crash_reports::desktop_latest_crash_collection_outcome,
            crate::desktop::crash_reports::desktop_reveal_crash_report_folder,
            commands::terminal_viewer::viewer_attach,
            commands::terminal_viewer::viewer_input,
            commands::terminal_viewer::viewer_resize,
            commands::terminal_viewer::viewer_scroll,
            commands::terminal_viewer::viewer_detach,
            commands::terminal_viewer::viewer_status,
            native_terminal::native_terminal_available,
            native_terminal::native_terminal_set_module_manager_shortcut,
            native_terminal::native_terminal_attach,
            native_terminal::native_terminal_reconcile_frame,
            native_terminal::native_terminal_set_frame,
            native_terminal::native_terminal_hide,
            native_terminal::native_terminal_show,
            native_terminal::native_terminal_focus,
            native_terminal::native_terminal_set_webview_interaction,
            native_terminal::native_terminal_detach,
            native_terminal::focus_trace::native_terminal_trace,
            agent_chat::agent_chat_endpoint,
            agent_chat::agent_chat_select,
            agent_chat::agent_chat_open_remote_in_t3,
            agent_chat::agent_chat_place,
            agent_chat::agent_chat_deselect,
            agent_chat::agent_chat_set_overlay,
            agent_chat::agent_chat_focus,
            agent_chat::agent_chat_close,
            agent_chat::agent_chat_host_restart,
            agent_chat::phone_access_read,
            agent_chat::phone_access_save_route,
            agent_chat::phone_pairing_create,
            agent_chat::phone_pairing_check,
            agent_chat::phone_pairing_withdraw,
            agent_chat::phone_device_revoke,
            agent_chat::agent_chat_host_install_status,
            agent_chat::agent_chat_host_install,
            agent_chat::agent_chat_host_install_cancel,
            agent_chat::agent_chat_host_install_from_file,
            agent_chat::agent_chat_host_reinstall,
            agent_chat::agent_chat_server_read,
            agent_chat::agent_chat_server_connect,
            agent_chat::agent_chat_server_check,
            agent_chat::agent_chat_server_set_mode,
            agent_chat::agent_chat_server_disconnect,
            $($acceptance_command),*
        ]
    };
}

#[cfg(feature = "desktop-acceptance")]
fn native_invoke_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static
{
    native_invoke_handler![native_terminal::native_terminal_retention_benchmark]
}

#[cfg(not(feature = "desktop-acceptance"))]
fn native_invoke_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static
{
    native_invoke_handler![]
}

fn trace_plugin(stage: &'static str) -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new(stage)
        .setup(move |application, _| {
            application.state::<DesktopStartupTrace>().record(stage);
            Ok(())
        })
        .on_webview_ready(|webview| {
            webview
                .state::<DesktopStartupTrace>()
                .record("main-webview-created");
        })
        .build()
}

/// Builds and runs the desktop application.
///
/// The `context` is produced by `tauri::generate_context!()` in the root
/// `ticketry` package: that macro reads the artifacts `tauri-build` writes
/// into its own `OUT_DIR`, and `tauri-build` stays with `tauri.conf.json` in
/// the root package. Passing the context in is the one seam that lets the
/// shell itself live here.
pub fn run(
    mut context: tauri::Context,
    file_logging_requested: bool,
    app_version: &str,
    commit: &str,
) {
    let process_started = std::time::Instant::now();
    let ownership = data_directory_ownership_for_startup();
    let hidden_start = cfg!(target_os = "macos") && super::background::starts_hidden(&ownership);
    if hidden_start {
        if let Some(window) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|window| window.label == MAIN_WINDOW_LABEL)
        {
            window.visible = false;
        }
    }
    let file_log = ticketry_diagnostics::configure_process_file_log(
        file_logging_requested,
        &ownership.data_directory,
        development_log_path(),
    );
    let startup_trace = DesktopStartupTrace::begin(file_log.clone(), process_started);
    startup_trace.record("ownership-and-file-log-ready");
    // Crash-report collection scans ~/Library/Logs/DiagnosticReports, which
    // took 90-120 ms on the main thread ahead of window creation. Nothing the
    // window needs depends on it, so it runs beside Tauri's builder and the
    // crash-reports state joins it on first use.
    let crash_collection = {
        let data_directory = ownership.data_directory.clone();
        let event_log_path = file_log.path().map(Path::to_path_buf);
        let startup_trace = startup_trace.clone();
        let app_version = app_version.to_owned();
        let commit = commit.to_owned();
        std::thread::spawn(move || {
            let diagnostic_reports_directory =
                ticketry_diagnostics::system_diagnostic_reports_directory();
            let crash_report = ticketry_diagnostics::collect_dirty_shutdown(
                &data_directory,
                &diagnostic_reports_directory,
                event_log_path.as_deref(),
                &app_version,
                &commit,
                Utc::now,
            );
            startup_trace.record("dirty-shutdown-collected");
            // Installed after collection clears the previous session's
            // attribution, so an early panic is never wiped by the scan.
            ticketry_diagnostics::install_panic_attribution_hook(&data_directory);
            #[cfg(debug_assertions)]
            if development_panic_abort_requested() {
                ticketry_diagnostics::force_development_panic_abort();
            }
            crash_report
        })
    };
    let crash_reports = CrashReportsRuntime::new(&ownership.data_directory, crash_collection);
    if let Some(error) = ownership.startup_error.as_deref() {
        eprintln!("Ticketry could not acquire data-directory ownership: {error}");
    }
    let graphql_api = ticketry_graphql_schema::transport_api();
    startup_trace.record("graphql-transport-built");
    let setup_graphql_api = graphql_api.clone();
    let builder = tauri::Builder::default()
        .plugin(trace_plugin("builder-started"))
        .plugin(startup_plugin(graphql_api.clone()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(trace_plugin("dialog-plugin-initialized"));
    let builder = edition_peripherals::with_launchkey_plugin(builder, |builder| {
        builder.plugin(trace_plugin("launchkey-plugin-initialized"))
    })
    .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(feature = "desktop-acceptance")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    // A chat web view shares the window; channel payloads must not wait in
    // Tauri's app-wide queue where its page could collect them.
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    let builder = builder.channel_interceptor(agent_chat::deliver_channel_payload);
    let native_handler = native_invoke_handler();
    // Registered last so its setup marks the end of plugin initialization.
    // Tauri creates the configured windows right after it and before `setup`,
    // so the gap to `tauri-setup-entered` is native window and WebView creation.
    let builder = builder.plugin(trace_plugin("plugins-initialized"));
    #[cfg(all(target_os = "macos", feature = "agent-chat"))]
    let builder = builder
        .manage(agent_chat::PhonePairingSlot::default())
        .manage(agent_chat::PhoneConnectCache::default());
    let chat_data_directory = ownership.data_directory.clone();
    let application = match builder
        .manage(ownership)
        .manage(crash_reports)
        .manage(file_log)
        .manage(startup_trace)
        .manage(crate::desktop::global_mcp_registration::GlobalMcpStartupRegistration::default())
        .manage(DesktopServiceState::new())
        .manage(DesktopLaunchRuntime::new())
        .manage(ViewerCommandState::new())
        .manage(native_terminal::NativeTerminalState::new())
        .manage(agent_chat::AgentChatState::for_data_directory(
            &chat_data_directory,
        ))
        .invoke_handler(ticketry_graphql_schema::combine_with_native_handler(
            edition_peripherals::with_voice_transcription_command(native_handler),
            graphql_api,
        ))
        .register_asynchronous_uri_scheme_protocol(
            document_protocol::DOCUMENT_SCHEME,
            document_protocol::serve_document_request,
        )
        .menu(crate::desktop::window_menu::build)
        .on_menu_event(|application, event| {
            if event.id() == super::main_window::CLOSE_MAIN_WINDOW_MENU_ID {
                if let Err(error) = super::main_window::request_close(application) {
                    eprintln!("Ticketry could not close its window: {error}");
                }
            }
        })
        .setup(move |application| initialize_services(application, &setup_graphql_api))
        .on_page_load(|webview, payload| {
            if webview.label() == MAIN_WEBVIEW_LABEL
                && payload.event() == tauri::webview::PageLoadEvent::Started
            {
                detach_transient_viewers_for_page_load(webview.app_handle());
                agent_chat::reset_agent_chat_for_page_load(webview.app_handle());
            }
            if webview.label() == MAIN_WEBVIEW_LABEL
                && payload.event() == tauri::webview::PageLoadEvent::Finished
            {
                if automated_startup_exit_requested() {
                    webview.app_handle().exit(0);
                } else {
                    // Release acceptance drives the real update path from here;
                    // an ordinary launch configures no run and returns at once.
                    app_updates::acceptance::run_if_requested(webview.app_handle());
                    // Chat tab acceptance, likewise inert unless its harness asked.
                    #[cfg(all(
                        target_os = "macos",
                        feature = "agent-chat",
                        feature = "desktop-acceptance"
                    ))]
                    crate::agent_chat::run_agent_chat_acceptance_if_requested(webview.app_handle());
                }
            }
        })
        .build(context)
    {
        Ok(application) => application,
        Err(error) => {
            eprintln!("Ticketry failed to initialize: {error}");
            if let DesktopLifecycleAction::Exit(code) =
                lifecycle_action(DesktopLifecycleEvent::FatalInitialization)
            {
                std::process::exit(code);
            }
            unreachable!("fatal initialization must exit")
        }
    };

    application.run(move |application, event| {
        let lifecycle_event = match &event {
            tauri::RunEvent::Ready => {
                #[cfg(target_os = "macos")]
                if !hidden_start && !automated_startup_exit_requested() {
                    edition_peripherals::request_microphone_on_ready(
                        crate::desktop::microphone_permission::request,
                    );
                }
                Some(DesktopLifecycleEvent::StartupReady)
            }
            tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if label == MAIN_WINDOW_LABEL => {
                api.prevent_close();
                Some(DesktopLifecycleEvent::MainWindowCloseRequested {
                    keep_running: cfg!(target_os = "macos")
                        && super::background::enabled(application),
                })
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => {
                if let Err(error) = super::main_window::show(application) {
                    eprintln!("Ticketry could not reopen its window: {error}");
                }
                None
            }
            tauri::RunEvent::Exit => {
                tear_down_before_exit(application);
                Some(DesktopLifecycleEvent::ApplicationShutdown)
            }
            _ => None,
        };

        match lifecycle_event.map(lifecycle_action) {
            Some(DesktopLifecycleAction::Exit(code)) => application.exit(code),
            Some(DesktopLifecycleAction::HideMainWindow) => {
                if let Err(error) = super::main_window::hide(application) {
                    eprintln!("Ticketry could not hide its window: {error}");
                }
            }
            Some(DesktopLifecycleAction::Continue | DesktopLifecycleAction::Finished) | None => {}
        }
    });
}
