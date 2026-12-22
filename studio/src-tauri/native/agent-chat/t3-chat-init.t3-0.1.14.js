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

  // Ticketry is always dark. T3's useTheme reads the appearance mode first
  // (light | dark | system), so this turns on T3's own dark: styles even on a light-mode
  // Mac. Never add the html "dark" class directly: useTheme toggles it and would remove it.
  // These keys live in the chat views' own data store (CHAT_DATA_STORE), so the user's
  // T3 Code app keeps its own appearance setting, attached server included.
  try {
    localStorage.setItem("t3code:theme-appearance-mode", "dark");
    localStorage.setItem("t3code:theme-follow-system", "false");
  } catch (e) {}

  // Chrome CSS. Runtime: header, sidebar and control report hidden; the
  // sidebar gap is inferred from the 1100 px chat column, not queried.
  // The hiding rules are Phase 0's t3-chat-chrome.t3-0.1.14.css (docs/plans/…-phase0/chrome,
  // kept as evidence); this file is now the one source.
  //
  // Then Ticketry's theme: the palette of studio/tailwind.config.ts mapped onto T3's
  // semantic tokens, and Ticketry's square corners (T664, app/styles/tailwind.css).
  // As in Studio's panes: the page is pane.panel (#111317), the same colour as the tab row
  // above the chat; the composer, code blocks and cards are inset in pane.bg (#0a0a0a)
  // with a pane.border edge, like Studio's text fields.
  // Every value is !important: this style tag lands before T3's stylesheets, and T3's
  // html[data-theme-id] block would otherwise point the tokens at a T3 theme's colours.
  // The composer sets its own --chat-composer-* tokens by class on its element, so those,
  // the grain texture and the radii are set on every element, not only inherited from root.
  //
  // The thread details card (CDN-3616) stays: T3 shows it inline at the top right when the
  // view is wide enough (about 1050 px and up in a probe). It keeps only the Workspace rows:
  // the machine, Open in <editor> and Add project script. Branch, Publish repository,
  // Changes and the rest act on a worktree Ticketry owns, or open other threads, so their
  // blocks are hidden by their data-thread-details-block-id (the order list in T3's
  // threadDetailsItems). Below that width T3 makes the card a popover; it is hidden
  // instead, so the narrow chat keeps its whole width.
  //
  // The header stays out of sight but is collapsed, not display:none, so its fixed titlebar
  // controls survive. Of those only T3's own "Toggle thread details panel" button shows; the
  // card is moved below it, where T3 puts it when its header shows. In popover mode that
  // button becomes the popover's trigger (aria-haspopup), and is hidden with the popover.
  const css = `
[data-slot="sidebar"][data-side="left"] { display: none !important; }
[data-slot="sidebar-gap"]               { display: none !important; }
[data-slot="sidebar-restore-edge"]      { display: none !important; }
[data-sidebar-control]                  { display: none !important; }
[data-slot="sidebar"][data-mobile="true"] { display: none !important; }

[data-chat-header] {
  height: 0 !important; min-height: 0 !important; padding: 0 !important;
  border: 0 !important; overflow: visible !important; visibility: hidden !important;
}
[data-chat-column] { --chat-header-height: 0px !important; }
[data-workspace-titlebar-controls] > :not(:has([data-panel-layout-controls])) { display: none !important; }
[data-panel-layout-controls] > :not([data-thread-panel-toggle]) { display: none !important; }
[data-thread-panel-toggle] { visibility: visible !important; }
[data-thread-panel-toggle]:has([aria-haspopup]) { display: none !important; }

[data-thread-details-panel="inline"] { margin-top: 40px !important; }
[data-thread-details-card] {
  background-color: #111317 !important; border-color: #2a2f3a !important;
  backdrop-filter: none !important; -webkit-backdrop-filter: none !important;
}
[data-thread-details-panel="popover"] { display: none !important; }
[data-thread-details-block-id]:not([data-thread-details-block-id="environment"]):not([data-thread-details-block-id="openIn"]):not([data-thread-details-block-id="scripts"]) {
  display: none !important;
}
[data-thread-details-card] section:not(:has([data-thread-details-block-id="environment"], [data-thread-details-block-id="openIn"], [data-thread-details-block-id="scripts"])) {
  display: none !important;
}

:root {
  color-scheme: dark !important;
  --background: #111317 !important;
  --app-chrome-background: #111317 !important;
  --foreground: #d6deeb !important;
  --card: #0a0a0a !important;
  --card-foreground: #d6deeb !important;
  --popover: #111317 !important;
  --popover-foreground: #d6deeb !important;
  --surface-raised: #0a0a0a !important;
  --primary: #7aa2f7 !important;
  --primary-foreground: #0a0a0a !important;
  --secondary: #1f2530 !important;
  --secondary-foreground: #d6deeb !important;
  --muted: #0a0a0a !important;
  --muted-foreground: #7a8599 !important;
  --placeholder: #7a8599 !important;
  --secondary-label: #9aa5b8 !important;
  --icon-muted: #7a8599 !important;
  --accent: #1f2530 !important;
  --accent-foreground: #d6deeb !important;
  --border: #2a2f3a !important;
  --input: #2a2f3a !important;
  --ring: #7aa2f7 !important;
  --message-surface: #1f2530 !important;
  --message-foreground: #d6deeb !important;
  --message-action: #7aa2f7 !important;
  --message-action-foreground: #0a0a0a !important;
  --message-action-hover: #9ab8ff !important;
  --error: #f7768e !important;
  --error-foreground: #f7768e !important;
  --error-surface: rgb(247 118 142 / 0.12) !important;
  --destructive: #f7768e !important;
  --destructive-foreground: #f7768e !important;
  --tool-error-icon: #f7768e !important;
  --warning: #e0af68 !important;
  --warning-foreground: #e0af68 !important;
  --warning-surface: rgb(224 175 104 / 0.12) !important;
  --success: #9ece6a !important;
  --success-foreground: #9ece6a !important;
  --info: #7dcfff !important;
  --info-foreground: #7dcfff !important;
  --update: #7aa2f7 !important;
  --update-foreground: #7aa2f7 !important;
  --toolbar-background: #111317 !important;
  --toolbar-foreground: #d6deeb !important;
  --toolbar-border: #2a2f3a !important;
  --toolbar-control: #1f2530 !important;
  --toolbar-control-foreground: #d6deeb !important;
  --toolbar-control-hover: #1f2530 !important;
  --code-background: #0a0a0a !important;
  --code-foreground: #d6deeb !important;
  --terminal-background: #111317 !important;
  --terminal-foreground: #d6deeb !important;
  --terminal-cursor: #7aa2f7 !important;
  --terminal-selection-background: #2d3a5a !important;
  --app-scrollbar-thumb: #2a2f3a !important;
  --app-scrollbar-thumb-hover: #7a8599 !important;
}
html, body { background-color: #111317 !important; }
::selection { background-color: #2d3a5a; }

*, *::before, *::after {
  --chat-composer-glass-surface: #0a0a0a !important;
  --chat-composer-attached-surface: #0a0a0a !important;
  --chat-composer-outline: #2a2f3a !important;
  --chat-composer-highlight: transparent !important;
  --surface-grain: none !important;
  --radius: 0px !important;
  --control-radius: 0px !important;
  border-radius: 0 !important;
}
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
  // Let through: Cmd+Shift+B exactly (mod+shift+b, threadPanel.toggle), which opens and
  // closes the thread details card. Studio's own chat chords do not use it (Module
  // Manager is Cmd+Shift+M), and the left sidebar's mod+b stays blocked.
  const letters = new Set(["k", "p", "n", "o", "u", "b"]);
  const brackets = new Set(["[", "]", "{", "}"]);
  window.addEventListener("keydown", (e) => {
    if (!e.metaKey) return;
    const key = (e.key || "").toLowerCase();
    const codeLetter = /^Key([A-Z])$/.exec(e.code || "");
    const keyIsLetter = /^[a-z]$/.test(key);
    const physical = !keyIsLetter && codeLetter ? codeLetter[1].toLowerCase() : "";
    const isLetter = (l) => key === l || physical === l;
    // While the view is narrow the toggle is the popover's trigger and the popover is hidden;
    // opening it would put the keyboard in a dialog nobody can see, so the chord stays blocked.
    const threadDetailsToggle = e.shiftKey && !e.altKey && !e.ctrlKey && key === "b" &&
      !document.querySelector("[data-thread-panel-toggle] [aria-haspopup]");
    const blocked = !threadDetailsToggle && (
      [...letters].some(isLetter) ||
      brackets.has(key) || e.code === "BracketLeft" || e.code === "BracketRight" ||
      (e.shiftKey && isLetter("f"))); // plain Cmd+F stays free
    if (blocked) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  }, { capture: true });
})();
