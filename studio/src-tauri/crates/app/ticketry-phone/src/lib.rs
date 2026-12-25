//! Ticketry's phone app: one phone-sized window onto a paired Mac.
//!
//! The app opens no board data and runs no agents. Its Rust half holds the
//! sign-in and makes every request, so the page never sees either.

mod commands;
mod document_scheme;
mod event_stream;
mod git_actions;
mod graphql_stream;
mod link_failure;
mod mac_address;
mod mac_client;
mod mac_files;
mod paired_mac;
mod phone_session;
#[cfg(test)]
mod phone_session_tests;
mod window_reveal;

use std::path::PathBuf;

use tauri::webview::PageLoadEvent;
use tauri::Manager;

use mac_client::LinkLimits;
use phone_session::PhoneSession;

/// Tests and development keep their sign-in apart from the installed app's.
const DATA_DIRECTORY_VARIABLE: &str = "TICKETRY_PHONE_DATA_DIR";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_directory = match std::env::var_os(DATA_DIRECTORY_VARIABLE) {
                Some(directory) => PathBuf::from(directory),
                None => app.path().app_data_dir()?,
            };
            app.manage(PhoneSession::open(&data_directory, LinkLimits::default()));
            window_reveal::reveal_eventually(app.handle());
            Ok(())
        })
        .on_page_load(|webview, page| match page.event() {
            PageLoadEvent::Started => {
                if let Some(session) = webview.try_state::<PhoneSession>() {
                    session.end_streams();
                }
            }
            PageLoadEvent::Finished => window_reveal::reveal(&webview.window()),
        })
        .register_asynchronous_uri_scheme_protocol(
            document_scheme::DOCUMENT_SCHEME,
            document_scheme::serve_document_request,
        )
        .invoke_handler(tauri::generate_handler![
            commands::phone_paired,
            commands::phone_pair,
            commands::phone_forget,
            commands::phone_graphql_execute,
            commands::phone_graphql_subscribe,
            commands::phone_graphql_unsubscribe,
            commands::phone_call,
        ])
        .run(tauri::generate_context!())
        .expect("run the Ticketry phone app");
}
