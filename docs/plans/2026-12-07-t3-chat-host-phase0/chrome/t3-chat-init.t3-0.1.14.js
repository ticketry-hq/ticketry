// ticketry: T3 chat document-start init script, pinned to t3@0.1.14 (commit d0773a65).
// Registered with WebviewBuilder::initialization_script for every chat web view.
// It runs before T3's own scripts. Its window listener is added before T3's, so in the
// capture phase it fires first. Never define window.desktopBridge: T3 treats it as
// Electron and turns on desktop-only shortcuts.
(function () {
  // Collapsed sidebar preference, read once by T3 at sidebar.tsx:164. Runtime: "false" read back.
  try { localStorage.setItem("chat_thread_sidebar_open", "false"); } catch (e) {}

  // Chrome CSS. Runtime: header, sidebar, control and details panel all report hidden.
  // Same rules as t3-chat-chrome.t3-0.1.14.css; keep the two in step.
  const css = `
[data-slot="sidebar"][data-side="left"] { display: none !important; }
[data-slot="sidebar-gap"]               { display: none !important; }
[data-slot="sidebar-restore-edge"]      { display: none !important; }
[data-sidebar-control]                  { display: none !important; }
[data-chat-header] { display: none !important; }
[data-chat-column] { --chat-header-height: 0px !important; }
[data-thread-details-panel] { display: none !important; }
[data-slot="sidebar"][data-mobile="true"] { display: none !important; }
`;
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
  // The spike (spike0c/src/main.rs KEYFILTER) matched e.key with metaKey || ctrlKey; this file
  // narrows that to Cmd and e.code. Only Cmd+N and Cmd+K were exercised at runtime; the
  // filter also covers mod+alt+n and mod+shift+f (project search), untested.
  // Cmd only: T3's "mod" is Cmd on macOS, and Ctrl+N/P/B/K/O are text-editing keys in the composer.
  // Match on e.code, because Option changes e.key on macOS.
  const blocked = new Set(["KeyK", "KeyP", "KeyN", "KeyO", "KeyU", "KeyB", "BracketLeft", "BracketRight"]);
  window.addEventListener("keydown", (e) => {
    const projectSearch = e.code === "KeyF" && e.shiftKey; // plain Cmd+F stays free
    if (e.metaKey && (blocked.has(e.code) || projectSearch)) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  }, { capture: true });
})();
