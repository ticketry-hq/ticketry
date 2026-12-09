//! Studio chords pressed inside a chat web view.
//!
//! A focused WKWebView gets every key, so Ticketry's keymap cannot see ⌘W or
//! ⌘→ while the user types in T3's composer. One AppKit local key monitor
//! (`native/libghostty_chat_key_monitor.m`) watches keyDown events whose first
//! responder sits inside a registered, visible chat view. For a Studio chord it
//! gives the keyboard back to the main page, as the Ghostty view does, and
//! reports the chord here; this module sends it on the existing
//! `native-terminal-chord` event with the chat view's label as the handle.
//! Zoom chords keep the keyboard in the chat: Studio zooms its page and the
//! chat page follows it (`view_placement.rs`). Every other key goes to the
//! page unchanged.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, EventTarget, Manager, Runtime, Webview};
use tokio::sync::oneshot;

use super::state::AgentChatState;
use super::view_placement::main_native_view;
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;
use crate::native_terminal::chords::{StudioChord, NATIVE_CHORD_EVENT};

/// Set once the monitor's install has been sent to the main thread.
static MONITOR_INSTALLED: AtomicBool = AtomicBool::new(false);

type ChordCallback = extern "C" fn(context: *mut c_void, code: u8, view: *mut c_void);

extern "C" {
    fn muxed_chat_key_monitor_install(
        callback: ChordCallback,
        context: *mut c_void,
        main_view: *mut c_void,
    );
    fn muxed_chat_key_monitor_register_view(view: *mut c_void);
    fn muxed_chat_key_monitor_unregister_view(view: *mut c_void);
    fn muxed_chat_view_holds_keyboard(view: *mut c_void) -> bool;
    fn muxed_chat_data_store_supported() -> bool;
}

/// Whether this macOS gives each chat view its own data store (macOS 14+).
pub(crate) fn data_store_supported() -> bool {
    unsafe { muxed_chat_data_store_supported() }
}

/// The native WKWebView behind a Tauri web view, read on AppKit's main thread.
pub(crate) async fn native_view<R: Runtime>(webview: &Webview<R>) -> Option<usize> {
    let (sender, receiver) = oneshot::channel();
    webview
        .with_webview(move |platform| {
            let _ = sender.send(platform.inner() as usize);
        })
        .ok()?;
    receiver.await.ok()
}

/// Registers a new chat view with the monitor, installing it on first use.
pub(crate) async fn register_chat_view<R: Runtime>(app: &AppHandle<R>, view: &Webview<R>) {
    let Some(pointer) = native_view(view).await else {
        return;
    };
    let main = main_native_view(app).await.unwrap_or(0);
    app.state::<AgentChatState>()
        .remember_native_view(pointer, view.label());
    // The monitor lives as long as the process; its one context is never freed.
    let install = !MONITOR_INSTALLED.swap(true, Ordering::AcqRel);
    let context = if install {
        Box::into_raw(Box::new(app.clone())) as usize
    } else {
        0
    };
    let _ = app.run_on_main_thread(move || unsafe {
        if install {
            muxed_chat_key_monitor_install(
                on_chat_chord::<R>,
                context as *mut c_void,
                main as *mut c_void,
            );
        }
        muxed_chat_key_monitor_register_view(pointer as *mut c_void);
    });
}

pub(crate) fn forget_chat_view<R: Runtime>(
    app: &AppHandle<R>,
    state: &AgentChatState,
    label: &str,
) {
    if let Some(pointer) = state.forget_native_view(label) {
        let _ = app.run_on_main_thread(move || unsafe {
            muxed_chat_key_monitor_unregister_view(pointer as *mut c_void);
        });
    }
}

/// Whether the keyboard (first responder) is inside this chat view.
pub(crate) async fn holds_keyboard<R: Runtime>(view: &Webview<R>) -> bool {
    let (sender, receiver) = oneshot::channel();
    let asked = view.with_webview(move |platform| {
        let holds = unsafe { muxed_chat_view_holds_keyboard(platform.inner()) };
        let _ = sender.send(holds);
    });
    asked.is_ok() && receiver.await.unwrap_or(false)
}

extern "C" fn on_chat_chord<R: Runtime>(context: *mut c_void, code: u8, view: *mut c_void) {
    // SAFETY: `context` is the AppHandle leaked in register_chat_view, never freed.
    let app = unsafe { &*(context as *const AppHandle<R>) };
    let Some(chord) = StudioChord::from_native(code) else {
        return;
    };
    let state = app.state::<AgentChatState>();
    let Some(label) = state.label_for_native_view(view as usize) else {
        return;
    };
    let Some(run_id) = state.views().view(&label).map(|view| view.run_id.clone()) else {
        return;
    };
    let _ = app.emit_to(
        EventTarget::webview(MAIN_WEBVIEW_LABEL),
        NATIVE_CHORD_EVENT,
        serde_json::json!({ "handle": label, "runId": run_id, "chord": chord.as_str() }),
    );
}
