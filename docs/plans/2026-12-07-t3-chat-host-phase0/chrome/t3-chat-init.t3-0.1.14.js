// ticketry: T3 chat document-start init script, pinned to t3@0.1.14 (commit d0773a65).
// Registered with WebviewBuilder::initialization_script for every chat web view.
// It runs before T3's own scripts. Its window listener is added before T3's, so in the
// capture phase it fires first. The CSS literal is the contents of
// t3-chat-chrome.t3-0.1.14.css. Never define window.desktopBridge: T3 treats it as
// Electron and turns on desktop-only shortcuts.
(function () {
  // Collapsed sidebar preference, read once by T3 at sidebar.tsx:164. Runtime: "false" read back.
  try { localStorage.setItem("chat_thread_sidebar_open", "false"); } catch (e) {}

  // Chrome CSS. Runtime: header, sidebar, control and details panel all report hidden.
  const css = "/* contents of t3-chat-chrome.t3-0.1.14.css */";
  const put = () => {
    const s = document.createElement("style");
    s.id = "ticketry-chrome";
    s.textContent = css;
    (document.head || document.documentElement).appendChild(s);
  };
  if (document.documentElement) put();
  else document.addEventListener("DOMContentLoaded", put, { once: true });

  // Chords that leave the thread (packages/shared/src/keybindings.ts:59-158):
  // mod+k palette, mod+p file picker, mod+n / mod+shift+o / mod+shift+n new chat,
  // mod+u usage, mod+b sidebar, mod+[ / mod+] history, mod+shift+[ / ] previous/next thread.
  // Runtime (spike0c r9): with this filter a synthetic Cmd+N and Cmd+K were swallowed and no
  // dialog opened; without it Cmd+N opened the "new thread in" palette.
  // Not covered: mod+shift+f (project search; "f" is not in the set) and mod+alt+n
  // (chat.newWithoutProject): on macOS, Option changes e.key, so match on e.code ("KeyN")
  // in Phase 1. Only Cmd+N and Cmd+K were exercised.
  const blocked = new Set(["k", "p", "n", "o", "u", "b", "[", "]", "{", "}"]);
  window.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && blocked.has(String(e.key).toLowerCase())) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  }, { capture: true });
})();
