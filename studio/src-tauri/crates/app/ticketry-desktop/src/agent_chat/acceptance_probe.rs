//! What the acceptance driver measures, read from AppKit rather than from
//! Ticketry's own view bookkeeping: whether a chat view is really hidden, the
//! route its page is on, and real key presses posted through AppKit's queue.

use std::ffi::c_void;
use std::time::Duration;

use tauri::{AppHandle, Runtime, Webview};
use tokio::sync::oneshot;

use super::key_monitor::native_view;
use super::route_guard::sample;
use ticketry_chat_host::RouteReport;

extern "C" {
    fn muxed_chat_probe_view_hidden(view: *mut c_void) -> bool;
    fn muxed_chat_probe_page_process(view: *mut c_void) -> i32;
    fn muxed_chat_probe_process_runs(process: i32) -> bool;
    fn muxed_chat_probe_post_key(
        view: *mut c_void,
        key_code: u16,
        character: u16,
        command: bool,
    ) -> bool;
}

/// A key the driver presses: AppKit key code, its character, and whether ⌘ is held.
#[derive(Clone, Copy)]
pub(crate) struct Key {
    pub(crate) name: &'static str,
    pub(crate) key_code: u16,
    pub(crate) character: u16,
    pub(crate) command: bool,
}

pub(crate) const COMMAND_RIGHT: Key = Key {
    name: "⌘→",
    key_code: 0x7C,
    character: 0xF703,
    command: true,
};
pub(crate) const COMMAND_LEFT: Key = Key {
    name: "⌘←",
    key_code: 0x7B,
    character: 0xF702,
    command: true,
};
pub(crate) const COMMAND_W: Key = Key {
    name: "⌘W",
    key_code: 13,
    character: b'w' as u16,
    command: true,
};
/// Zoom is reported to Studio, but the keyboard stays with the chat page.
pub(crate) const COMMAND_EQUALS: Key = Key {
    name: "⌘=",
    key_code: 0x18,
    character: b'=' as u16,
    command: true,
};
pub(crate) const PLAIN_A: Key = Key {
    name: "a",
    key_code: 0,
    character: b'a' as u16,
    command: false,
};

/// Runs `work` on AppKit's main thread and waits up to a second for it.
async fn on_main<R: Runtime, T: Send + 'static>(
    app: &AppHandle<R>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(work());
    })
    .ok()?;
    tokio::time::timeout(Duration::from_secs(1), receiver)
        .await
        .ok()?
        .ok()
}

/// The native view behind a web view, as an address the probes accept.
pub(crate) async fn view_address<R: Runtime>(webview: &Webview<R>) -> Option<usize> {
    native_view(webview).await
}

/// The process running the page of the chat view at `address`.
pub(crate) async fn page_process<R: Runtime>(app: &AppHandle<R>, address: usize) -> Option<i32> {
    // SAFETY: runs on AppKit's main thread while the driver's chat is open.
    on_main(app, move || unsafe {
        muxed_chat_probe_page_process(address as *mut c_void)
    })
    .await
    .filter(|process| *process > 0)
}

pub(crate) fn process_runs(process: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe { muxed_chat_probe_process_runs(process) }
}

/// Whether AppKit shows the view; `None` when the question could not be asked.
pub(crate) async fn is_hidden<R: Runtime>(app: &AppHandle<R>, address: usize) -> Option<bool> {
    on_main(app, move || unsafe {
        muxed_chat_probe_view_hidden(address as *mut c_void)
    })
    .await
}

/// Posts one key press to the window holding the view at `address`.
pub(crate) async fn press<R: Runtime>(app: &AppHandle<R>, address: usize, key: Key) -> bool {
    on_main(app, move || unsafe {
        muxed_chat_probe_post_key(
            address as *mut c_void,
            key.key_code,
            key.character,
            key.command,
        )
    })
    .await
    .unwrap_or(false)
}

/// The page's current path, or `None` if the page did not answer.
/// The page's route report, as the guard reads it; `None` when the page does
/// not answer within the guard's sample timeout.
pub(crate) async fn page_report<R: Runtime>(webview: &Webview<R>) -> Option<RouteReport> {
    sample(webview).await
}
