//! The application menu: Tauri's default menu with Ticketry's own Close Window.
//!
//! The stock item is bound to `Cmd+W` and closes the key window outright. Studio
//! uses `Cmd+W` for its `close-tab` binding, so the stock item is removed and
//! the keydown reaches the WebView (CODING-1547). In its place the Window menu
//! gets a Close Window item on `Shift+Cmd+W` that sends the main window's close
//! request (`main_window.rs`). That request is the same one the red button
//! sends, so the background setting decides whether the window hides or
//! Ticketry quits (`lifecycle.rs`).

use tauri::menu::{Menu, MenuItem, MenuItemKind, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Runtime};

use super::main_window::CLOSE_MAIN_WINDOW_MENU_ID;

const CLOSE_WINDOW_TEXT: &str = "Close Window";

/// Ticketry's Close Window item: its id, text and accelerator.
struct CloseWindowItem {
    id: &'static str,
    text: &'static str,
    accelerator: &'static str,
}

const CLOSE_WINDOW_ITEM: CloseWindowItem = CloseWindowItem {
    id: CLOSE_MAIN_WINDOW_MENU_ID,
    text: CLOSE_WINDOW_TEXT,
    accelerator: "CmdOrCtrl+Shift+W",
};

pub(crate) fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let menu = Menu::default(app)?;
    for item in menu.items()? {
        let MenuItemKind::Submenu(submenu) = item else {
            continue;
        };
        for child in submenu.items()? {
            if is_close_window(&child) {
                submenu.remove(&child)?;
            }
        }
        if let Some(close) = close_item_for(submenu.id().as_ref()) {
            submenu.append(&MenuItem::with_id(
                app,
                close.id,
                close.text,
                true,
                Some(close.accelerator),
            )?)?;
        }
        if submenu.items()?.is_empty() {
            menu.remove(&submenu)?;
        }
    }
    Ok(menu)
}

/// The Window submenu, and only it, gets Ticketry's Close Window.
fn close_item_for(submenu_id: &str) -> Option<&'static CloseWindowItem> {
    (submenu_id == WINDOW_SUBMENU_ID).then_some(&CLOSE_WINDOW_ITEM)
}

fn is_close_window<R: Runtime>(item: &MenuItemKind<R>) -> bool {
    matches!(item, MenuItemKind::Predefined(predefined)
        if predefined.text().is_ok_and(|text| is_stock_close_text(&text)))
}

fn is_stock_close_text(text: &str) -> bool {
    text == CLOSE_WINDOW_TEXT
}

// AppKit menus can only be built on the main thread, which the test harness
// does not use, so these tests check the menu's choices. The installed app
// check on the two-Mac checklist covers the built menu.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_window_sends_the_close_request_and_leaves_cmd_w_to_studio() {
        assert!(is_stock_close_text("Close Window"));
        assert!(!is_stock_close_text("Minimize"));
        let close = close_item_for(WINDOW_SUBMENU_ID).expect("Window menu gets Close Window");
        assert_eq!(close.id, CLOSE_MAIN_WINDOW_MENU_ID);
        assert_eq!(close.text, "Close Window");
        assert_eq!(close.accelerator, "CmdOrCtrl+Shift+W");
        assert!(close_item_for("edit").is_none());
    }
}
