//! Chat needs both halves of a desktop build: the `agent-chat` Cargo feature
//! and a page built with `VITE_TICKETRY_AGENT_CHAT=1`. With only one, the app
//! starts chats it never shows, so the build script refuses to embed the page.

/// Written into the built page by `studio/scripts/agent-chat-page-record.mjs`.
pub(crate) const PAGE_RECORD: &str = "agent-chat-page.txt";

const REMEDY: &str = "Build with `bun run desktop:build`, which turns both on (or both off with \
     TICKETRY_AGENT_CHAT=0). When running Tauri directly, pass `--features agent-chat` and \
     VITE_TICKETRY_AGENT_CHAT=1 together, or neither.";

/// Compares the native shell with the embedded page's record (`None` when the
/// page has no record).
pub(crate) fn require_matching_page(
    native_chat: bool,
    page_record: Option<&str>,
) -> Result<(), String> {
    let page_chat = match page_record.map(str::trim) {
        Some("on") => true,
        Some("off") => false,
        Some(other) => {
            return Err(format!(
                "the built page's {PAGE_RECORD} says {other:?}, not on or off. {REMEDY}"
            ))
        }
        None => {
            return Err(format!(
                "the built page has no {PAGE_RECORD}, so it is missing or out of date. {REMEDY}"
            ))
        }
    };
    match (native_chat, page_chat) {
        (true, false) => Err(format!(
            "the native app has chat but the page does not, so chats would start and never \
             appear. {REMEDY}"
        )),
        (false, true) => Err(format!(
            "the page has chat but the native app does not, so it would offer chats that cannot \
             start. {REMEDY}"
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::require_matching_page;

    #[test]
    fn matching_halves_build() {
        assert_eq!(require_matching_page(true, Some("on\n")), Ok(()));
        assert_eq!(require_matching_page(false, Some("off\n")), Ok(()));
    }

    #[test]
    fn native_chat_without_page_chat_is_refused() {
        let error = require_matching_page(true, Some("off\n")).unwrap_err();
        assert!(error.contains("the page does not"), "{error}");
        assert!(error.contains("bun run desktop:build"), "{error}");
    }

    #[test]
    fn page_chat_without_native_chat_is_refused() {
        let error = require_matching_page(false, Some("on\n")).unwrap_err();
        assert!(error.contains("the native app does not"), "{error}");
    }

    #[test]
    fn an_unrecorded_or_unreadable_page_is_refused() {
        for native_chat in [true, false] {
            assert!(require_matching_page(native_chat, None).is_err());
            assert!(require_matching_page(native_chat, Some("")).is_err());
            assert!(require_matching_page(native_chat, Some("1")).is_err());
        }
    }
}
