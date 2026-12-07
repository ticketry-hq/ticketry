// ticketry: T3 chat document-start init script, pinned to t3@0.1.14 (commit d0773a65).
// Registered with WebviewBuilder::initialization_script for every chat web view.
// It runs before T3's own scripts. Its window listener is added before T3's, so in the
// capture phase it fires first. Never define window.desktopBridge: T3 treats it as
// Electron and turns on desktop-only shortcuts.
//
// STATUS: this exact file has not run in a web view. Its key logic was checked in Node
// against 13 synthetic cases (README, "Post-review checks"). Spike 0C r9 ran an earlier
// filter (spike0c/src/main.rs KEYFILTER: e.key, Cmd or Ctrl). Phase 1 must run this file
// with real key presses, including a non-US layout case, before it ships.
(function () {
  // Collapsed sidebar preference, read once by T3 at sidebar.tsx:164. Runtime evidence that it
  // took effect: data-sidebar-state="collapsed" in r3 a_afterSignIn (the read-back proves nothing,
  // since this line writes it).
  try { localStorage.setItem("chat_thread_sidebar_open", "false"); } catch (e) {}

  // Chrome CSS. Runtime: header, sidebar, control and details panel report hidden; the
  // sidebar gap is inferred from the 1100 px chat column, not queried.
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
  // mod+u usage, mod+b sidebar, mod+[ / mod+] history, mod+shift+[ / ] previous/next thread,
  // mod+shift+f project search.
  //
  // Runtime (spike0c r9, synthetic events on window): with the spike's e.key filter, Cmd+N was
  // swallowed and no dialog opened; without it Cmd+N opened the "new thread in" palette. Cmd+K
  // has no clean control (unfiltered it left no dialog, probably closing the Cmd+N palette); only
  // the filter's own counter shows Cmd+K was caught.
  //
  // Cmd only: T3's "mod" is Cmd on macOS, and Ctrl+N/P/B/K/O are text-editing keys in the composer.
  // Match the layout letter from e.key (on Dvorak, Cmd+K is physical KeyV with e.key "k").
  // Fall back to the physical letter from e.code only when e.key is not a Latin letter
  // (Option changes e.key on macOS; non-Latin layouts). Never block on e.code alone when
  // e.key is a letter, or Dvorak's Cmd+X (physical KeyB) would lose cut.
  //
  // Deliberately NOT blocked, left to Ticketry's route guard (see the plan, section 6):
  // mod+shift+t reopen closed, mod+z thread undo (can undo an archive), mod+alt+enter send and
  // new thread, mod+j T3 terminal, mod+shift+x / g / l workspace, branch, previous worktree.
  // Known cost: blocking mod+b also blocks composer bold.
  const letters = new Set(["k", "p", "n", "o", "u", "b"]);
  const brackets = new Set(["[", "]", "{", "}"]);
  window.addEventListener("keydown", (e) => {
    if (!e.metaKey) return;
    const key = (e.key || "").toLowerCase();
    const codeLetter = /^Key([A-Z])$/.exec(e.code || "");
    const keyIsLetter = /^[a-z]$/.test(key);
    const physical = !keyIsLetter && codeLetter ? codeLetter[1].toLowerCase() : "";
    const isLetter = (l) => key === l || physical === l;
    const blocked =
      [...letters].some(isLetter) ||
      brackets.has(key) || e.code === "BracketLeft" || e.code === "BracketRight" ||
      (e.shiftKey && isLetter("f")); // plain Cmd+F stays free
    if (blocked) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  }, { capture: true });
})();
