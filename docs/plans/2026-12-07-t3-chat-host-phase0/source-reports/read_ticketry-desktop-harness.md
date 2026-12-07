# Phase 0C inputs (steps 10–14): a throwaway child web view in a development desktop build

## How this was checked

- **Ticketry:** read at `21a58ef7` (HEAD of `feature/t3-chat-host-phase0`). Paths below are relative to the repo root. Nothing was modified.
- **Crates:** downloaded from static.crates.io into the session scratchpad. Each sha256 was checked against `studio/src-tauri/Cargo.lock` and all matched:
  - tauri 2.11.5, tauri-runtime-wry 2.11.4, tauri-runtime 2.11.3, wry 0.55.1, tauri-utils 2.9.3, url 2.5.8
  - tauri-plugin-wdio-webdriver 1.3.0, taurpc 0.8.2, taurpc-macros 0.8.2
  - tauri-plugin-dialog 2.6.0, tauri-plugin-opener 2.5.5, tauri-plugin-updater 2.10.1
- **launchkey-adaptor:** read from the cargo git checkout at rev `60e7b54`.
- **Crate citations:** written as `<crate>-<ver>/<path>:<line>`.
- **T3 tree:** not needed for these four questions and not opened. No t3 binary was run.

---

## 0. Blocking: a second web view takes `main` out of the "webview window" category

This affects step 10 itself, the Ghostty tab in step 14, and the desktop test harness. It is not in the plan.

**What happens**

- Tauri treats a window as a "webview window" only while every web view in it carries the window's own label.
  - `tauri-2.11.5/src/window/mod.rs:1160-1162`: `fn is_webview_window(&self) -> bool { self.webviews().iter().all(|w| w.label() == self.label()) }`
  - Web view labels are unique, so adding `t3-chat-a` to window `main` makes this false for as long as the child exists.
- **Consequence 1: Ticketry's own commands fail.**
  - Every command argument of type `tauri::WebviewWindow` fails before its handler runs, with "current webview is not a WebviewWindow" (`tauri-2.11.5/src/webview/webview_window.rs:1489-1497`).
  - Ticketry commands that take this argument:
    - **Native terminal:** all `native_terminal_*` commands.
      - `crates/app/ticketry-desktop/src/native_terminal/macos/presentation_commands.rs:5,59,115,213,247,320`
      - `…/macos/attach_commands.rs:15`
      - `…/native_terminal/manager_shortcut.rs:5`
      - `…/macos/state.rs:83,221`
      - `…/macos/retention_benchmark_commands.rs:12`
    - **Desktop:**
      - `desktop_launch_default_coding_agent`, `desktop_append_frontend_log`, `desktop_file_logging_enabled`, `desktop_pick_folder` (`…/desktop/commands.rs:31,78,93,117`)
      - crash reports (`…/desktop/crash_reports.rs:71,80`)
      - global MCP setup (`…/desktop/commands/global_mcp_setup.rs:15,32`)
      - directory trust (`…/desktop/commands/directory_trust.rs:18`)
      - Handy (`…/desktop/handy.rs:20`)
  - (All paths above are under `studio/src-tauri/`.)
  - `desktop_runtime_configuration` takes no window argument (`commands.rs:23`), so startup should survive.
  - **Not affected:**
    - GraphQL (TauRPC): no `WebviewWindow` in `taurpc-0.8.2/src` or `taurpc-macros-0.8.2/src`, and the in-repo `crates/foundation/tauri-graphql/src` has none either.
    - dialog, opener and updater: mention `WebviewWindow` only in doc comments (`tauri-plugin-dialog-2.6.0/src/lib.rs:79`, `tauri-plugin-opener-2.5.5/src/lib.rs:169`, `tauri-plugin-updater-2.10.1/src/lib.rs:32`).
    - launchkey-adaptor: no `WebviewWindow` match.
    - Core `event`/`webview` plugin commands take `Webview<R>` (`tauri-2.11.5/src/event/plugin.rs:16,26`; `src/webview/plugin.rs:53-64,86-92`).
- **Consequence 2: the main page drops out of every `webview_windows()` lookup.**
  - `Manager::get_webview_window` and `webview_windows()` filter on the same check (`tauri-2.11.5/src/lib.rs:575-602`).
- **Consequence 3: the WebDriver harness loses the main page, not just the child.** See section 1.

**Fix for the throwaway (mechanical)**

- In those files, change `tauri::WebviewWindow` to `tauri::Webview`. `Webview` has every method used:
  - `run_on_main_thread` (`tauri-2.11.5/src/webview/mod.rs:1375`)
  - `with_webview` (`:1668`)
  - `label`
  - `Emitter` (`:2291`)
  - `Manager` (`:2293`), so `.dialog()` still resolves
  - `window()` (`:1595`)
- In `desktop_pick_folder`, change `.set_parent(&window)` to `.set_parent(&window.window())` (`commands.rs:117-127`).
- After the change, the existing label checks such as `window.label() != MAIN_WINDOW_LABEL` (`commands.rs:33`, `crash_reports.rs:61-67`) compare the calling web view's label. That is the right check once a window holds two web views.
  - A check on the window label (or a `Window` argument) would also pass for the chat view, because the chat view's window is also `main`.
  - **Phase 1 should carry this rule forward:** gate on the web view label, never the window label.

---

## 1. `studio/e2e-desktop`: how it drives the real WKWebView, and what a second web view needs

**How it works today**

- `studio/e2e-desktop/README.md` is the only file in that folder.
  - The command builds a debug Tauri app "with the test-only embedded WebDriver feature" and drives the React UI in the macOS WKWebView with no Vite server (`README.md:9-11`).
  - It cannot produce a Playwright trace (`:56-58`).
  - The WebDriver exists only under the Rust `desktop-acceptance` feature (`:62-64`).
- **Driver:**
  - Rust side: `tauri-plugin-wdio-webdriver = "=1.3.0"`, optional, behind `desktop-acceptance` (`studio/src-tauri/crates/app/ticketry-desktop/Cargo.toml:9-11,38`). It is registered at `…/src/desktop/run.rs:162-163`.
  - Node side: `webdriverio` (`studio/package.json:119`).
  - Connection: `remote({ hostname: "127.0.0.1", port, capabilities: { "wdio:tauriServiceOptions": { windowLabel: "main" } } })` (`studio/scripts/desktop-webdriver-session.mjs:87-96`).
  - Port: set through `TAURI_WEBDRIVER_PORT` (`studio/scripts/desktop-installation.mjs:97`; plugin `tauri-plugin-wdio-webdriver-1.3.0/src/lib.rs:24`).
- **Build:** `tauri build --debug --no-bundle --features desktop-acceptance[,edition]`, run after `libghostty:prepare` (`studio/scripts/desktop-installation/acceptance-build.mjs:40-50`). `TICKETRY_DESKTOP_ACCEPTANCE_SKIP_BUILD=1` reuses an existing build (`README.md:91-92`).
- **Acceptance-only Ticketry commands:** these already have a precedent. `native_terminal_retention_benchmark` is added only under `desktop-acceptance` (`run.rs:70-80`) and has a capability entry (`capabilities/studio-main.json:44`).

**Can it observe or drive a second child web view? No, in two ways.**

1. **The plugin addresses windows only.**
   - Every lookup goes through `app.webview_windows()`: executor lookup, the window-handle list and switch-to-window (`tauri-plugin-wdio-webdriver-1.3.0/src/server/mod.rs:31-53`; `src/server/handlers/window.rs:52-61,104-113`).
   - Session start does the same (`src/server/handlers/session.rs:24-31,157-177`).
   - The executor stores a `WebviewWindow<R>` (`src/platform/mod.rs:34-40`; `src/platform/macos.rs:35-42`; trait `src/platform/executor.rs:132`).
   - So a child web view never gets a window handle.
2. **Adding the child also hides `main` from the plugin.** Because of section 0, `webview_windows()` drops `main`, and every WebDriver command then returns `no_such_window` (`server/mod.rs:37-42`).

**Side effect in acceptance builds.** The plugin's `on_webview_ready` runs on every web view. It replaces the WKWebView's UI delegate and installs its eval handler (`src/lib.rs:80`; `src/platform/macos.rs:112-132`). The chat view will therefore have the plugin's UI delegate in acceptance builds, but not in `desktop:dev`.

**WebDriver has no command for native first responder or stacking order** in any case.

**Smallest additions, cheapest first**

- **(a) No new code, for steps 11–14 by hand.**
  - Debug builds make every web view inspectable: `with_devtools(webview_attributes.devtools.unwrap_or(true))` under `debug_assertions` (`tauri-runtime-wry-2.11.4/src/lib.rs:5209-5212`), which calls `setInspectable(true)` (`wry-0.55.1/src/wkwebview/mod.rs:538-548`).
  - So Safari ▸ Develop lists the main page and each chat view separately.
  - Step 12 can run `window.__TAURI_INTERNALS__.invoke(...)` from the chat view's console.
- **(b) A throwaway probe command, `chat_spike_probe`.**
  - It runs in the main page; call it from the main page's Web Inspector console.
  - Using `Webview::with_webview` (`tauri-2.11.5/src/webview/mod.rs:1668`) on main and on each chat view, it reports:
    - `url()` (`:1680`) and hidden state;
    - whether `[[wk window] firstResponder]` is the chat WKWebView or a descendant of it;
    - the index of the main WKWebView, each chat WKWebView and each Ghostty view in `superview.subviews`.
  - JS results come from `Webview::eval_with_callback` (`:1929-1940`).
  - The precedent for the first-responder read is `muxed_ghostty_view_is_focused` (`studio/src-tauri/native/libghostty_view_bridge.m:180-183`). The throwaway needs a small `.m` function or `objc2`, because Ticketry's native code is compiled C/ObjC (`native/*.m`).
- **(c) Automated harness: a `[patch.crates-io]` local copy of `tauri-plugin-wdio-webdriver` 1.3.0.**
  - Swap `webview_windows()` for `webviews()`. That method is gated on `unstable` (`tauri-2.11.5/src/lib.rs:568-573`), and `get_webview` is at `:562-566`.
  - Swap `WebviewWindow<R>` for `Webview<R>`:
    - `server/mod.rs:31-53`
    - `handlers/window.rs` (lines 61, 88, 94, 113)
    - `platform/mod.rs:34-40`
    - `platform/macos.rs` (the stored field and `fn window()`, around lines 35-42 and 192)
    - `executor.rs:132`
  - Route the few window-level calls through `.window()`: `outer_position`, `outer_size`, `inner_size`, `is_fullscreen`, `maximize` and similar (`executor.rs:1475-1553`).
  - `url()`, `label()`, `app_handle()` and `with_webview` already exist on `Webview`.
  - Then `browser.switchToWindow("t3-chat-a")` evaluates JS and reads the URL in the child.
  - First responder and z-order still need (b).

---

## 2. The native libghostty placement commands (the model for chat web view commands)

**Commands and where they live**

- Registered in `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/run.rs:54-64`, and in the app manifest at `studio/src-tauri/build.rs:15-57`.
- The macOS implementation is gated on `all(target_os = "macos", feature = "native-libghostty")`, with a stub otherwise (`…/src/native_terminal.rs:24-29`). The feature is on by default (`studio/src-tauri/Cargo.toml` `[features] default = ["native-libghostty"]`).

| Step | Rust command | Native call |
|---|---|---|
| create | `native_terminal_attach` (`…/native_terminal/macos/attach_commands.rs:15`) | Parent view is the main WKWebView itself: `webview_ns_view` returns `webview.inner()` (`…/macos/lifecycle.rs:237-247`, used at `attach_commands.rs:48,70`). `muxed_ghostty_view_new` (`native/libghostty_view_bridge.m:3-15`). The view's init stores `_webview = parent`, makes it transparent, and inserts the view as a sibling below it (`native/libghostty_view.m:99-101`). |
| place | `native_terminal_set_frame` (`presentation_commands.rs:3-55`), and `native_terminal_reconcile_frame` during preparation | `muxed_ghostty_view_set_frame` (`libghostty_view_bridge.m:64-98`) maps DOM px into the WKWebView's `safeAreaRect` with `scale = viewport / viewportWidth` (handles zoom hotkeys and fullscreen safe area), then converts to the superview. |
| show | `native_terminal_show` (`presentation_commands.rs:113-209`) | `muxed_ghostty_view_show` = set frame, then present: place above the web view, unhide, accept input (`libghostty_view_bridge.m:142-152,168-178`) |
| hide | `native_terminal_hide` (`presentation_commands.rs:57-111`) | Reads "was focused" before hiding. If first responder, hands it to `superview`, then places the view below the web view and hides it (`libghostty_view_bridge.m:154-166`). |
| focus | `native_terminal_focus` (`presentation_commands.rs:210-241`) | Refused unless the view is presented. `makeFirstResponder:view` (`libghostty_view_bridge.m:195-201`) |
| overlay / input owner | `native_terminal_set_webview_interaction` (`presentation_commands.rs:243-305`), generation-fenced through `ordering.transition` | `muxed_ghostty_view_set_webview_interaction` (`libghostty_view_bridge.m:203-239`): moves first responder back to the web view, re-orders the sibling, and retries the focus handoff on the next run-loop pass because WebKit can retake first responder |
| close | `native_terminal_detach` (`presentation_commands.rs:320-325`) | `muxed_ghostty_view_free`, which calls `removeFromSuperview` (`libghostty_view_bridge.m:17-43`) |

**Compositing model.** `native/libghostty_webview_composition.m:1-40` describes it: transparent WebKit pixels do not make the WKWebView transparent to hit testing. So the native view is re-ordered with `addSubview:positioned:relativeTo:` inside `webview.superview`:

- **above** the web view while native input is on;
- **below** it while a DOM overlay owns input. It stays visible through transparent DOM pixels and receives no clicks.

The same file paints `webview.superview`'s layer in the terminal colour (`:19-25`).

**How the frontend sends the placeholder rectangle**

- `clippedNativeTerminalFrame(host)` takes `getBoundingClientRect()`, clips it to `innerWidth`/`innerHeight`, and sends `{x, y, width, height, viewportWidth, viewportHeight}` (`studio/src/features/agents/terminal/internal/nativeTerminalFrame.ts:1-27`).
- The Rust type is `NativeTerminalFrame`, camelCase (`…/native_terminal/frames.rs:13-22`). It is validated at `:24-40`.
- `useNativeViewerFrameSync` re-sends `native_terminal_set_frame` on every requestAnimationFrame-throttled trigger: ResizeObserver, window `resize`/`scroll`, Tauri `onMoved`, `onScaleChanged`. It does so only while the viewer is presented and visible (`…/internal/useNativeViewerHostEffects.ts:88-164`).
- The attach and show calls are in `…/internal/nativeViewerLifecycle.ts:163-168,238`.

**How overlays hide or lower the native view**

- **Modal-class overlays:** `modalOcclusionActive()` / `useModalOcclusionActive()` cover the modal stack, `DialogHost`, Module Manager and `*-configuration` (`…/terminal/internal/modalOcclusion.ts:7-37`).
  - The terminal stays presented beneath them.
  - Module Manager also suppresses visibility.
- **Lighter overlays:** `WEBVIEW_OVERLAY_SELECTOR` = `[aria-modal=true]`, `[role=menu]`, `[role=listbox]`, `[role=tooltip]`, `[data-native-terminal-overlay]` (`…/internal/useNativeWebViewSiblingInteraction.ts:7-13`).
  - A MutationObserver and resize/scroll listeners lower the selected terminal whenever any overlay exists (`:144-177`, `lowerSelected` at `:106-111`).
  - Overlay frames are sent but only validated natively (`presentation_commands.rs:251`). Ordering is a whole-view flip.
- **Case 124:**
  - Matrix row: `studio/docs/overhaul-acceptance.md:133`.
  - Test: `studio/src/test/overhaulTaskWorkspaceSettingsOcclusionAcceptance.test.tsx:364-421`, in `[overhaul-124]`, with neighbours 123 at `:285` and 126 at `:423`.
  - It is a Vitest test with a mocked `invoke`, not a native test. It asserts the ordering of `native_terminal_show`/`hide` calls when a pending Settings hide must shield a newer destination.

**Focus handoff and keyboard**

- Clicking a terminal host: `pointerdown` selects it and `mousedown` `preventDefault` stops WebKit taking focus back (`useNativeWebViewSiblingInteraction.ts:122-142`). Then `set_webview_interaction(webviewFocus:false)` raises the view and makes it first responder.
- Programmatic focus goes through `selectNativeTerminalInput` (`:86-92`).
- While Ghostty is first responder, the main page receives no key events. Ghostty recognises Studio chords natively and emits `native-terminal-chord` back to the page (`…/native_terminal/chords.rs:1-16`; `studio/src/app/navigation/nativeTerminalChords.ts:33`).
- **A focused chat WKWebView has no such path.** Ticketry shortcuts will not fire while it has focus. Step 14 should record which shortcuts are lost.

---

## 3. Window, dependency and capability, and what to change

**Where the window is built**

- Declared in config, not in code.
  - `studio/src-tauri/tauri.conf.json:13-25` declares `"label": "main"`.
  - `desktop:dev` overrides it with an equivalent window via `--config` (`studio/scripts/desktop-dev.mjs:231-260`).
- Tauri creates it after plugin setup (comment at `run.rs:165-167`). `.setup(initialize_services)` is at `run.rs:188`.
- `MAIN_WINDOW_LABEL = "main"` is at `…/desktop/lifecycle.rs:14`.
- `on_page_load` already acts only for the `main` label (`run.rs:189-206`). A chat view's page loads will not detach Ghostty viewers.

**Cargo line.** `studio/src-tauri/Cargo.toml:137`, under `[workspace.dependencies]` (header at `:111`): `tauri = "=2.11.5"`.

- Change it to `tauri = { version = "=2.11.5", features = ["unstable"] }`.
- The feature is `unstable = ["tauri-runtime-wry?/unstable"]` (`tauri-2.11.5/Cargo.toml:130`).
- `Window::add_child` is `#[cfg(any(test, all(desktop, feature = "unstable")))]` (`tauri-2.11.5/src/window/mod.rs:1126-1146`).
- I could not confirm whether `tauri dev` rewrites the workspace `tauri` features. Run `git diff studio/src-tauri/Cargo.toml` after the first launch.

**`unstable` changes the main web view even with no child.** This is not additive.

- With the feature on, the window's own web view is created as `WebviewKind::WindowChild` instead of `WindowContent` (`tauri-runtime-wry-2.11.4/src/lib.rs:4683-4687`), with full-window auto-resize rates (`:4993-5005`).
- On macOS that means:
  - plain `ns_view.addSubview(webview)` (`wry-0.55.1/src/wkwebview/mod.rs:665-666`);
  - instead of the `WryWebViewParent` wrapper, `setContentView` and the initial `makeFirstResponder(webview)` (`:671-686`, the wry #739 keyboard fix).
- Ghostty's sibling container and painted background are `webview.superview` (`libghostty_webview_composition.m:22-25,35-38`). That container becomes tao's content view.
- **Run a baseline with `unstable` on and no child** to check:
  - keyboard focus on first load;
  - terminal click-to-focus;
  - the transparent background colour;
  - overlay lowering.
- That separates `unstable` regressions from child-web-view effects.

**Child web view API (2.11.5)**

- `Window::add_child(builder, position, size)` runs on the main thread and blocks for the result (`window/mod.rs:1129-1146`). When already on the main thread it runs inline (`tauri-runtime-wry-2.11.4/src/lib.rs:235-255,1982-1984`), so calling it from a sync command does not deadlock.
- On macOS the child is created with `build_as_child` (`tauri-runtime-wry-2.11.4/src/lib.rs:5245`), which calls `ns_view.addSubview` on the same content view (`wry-0.55.1/src/wkwebview/mod.rs:167-191,665-666`).
  - Main web view, chat web views and Ghostty views all end up as siblings in one container.
  - A child added later sits on top.
- `WebviewBuilder` methods used:
  - `new(label, WebviewUrl)` (`webview/mod.rs:348`)
  - `on_navigation` (`:528`)
  - `incognito` (`:997`)
  - `auto_resize` (`:1036`)
  - `data_store_identifier` (`:1088`; macOS 14+)
- `Webview` methods used:
  - `close`, `set_bounds`, `set_focus`, `hide`, `show` (`:1502-1549`)
  - `bounds`, `position`, `size` (`:1574-1587`)
  - `url` (`:1680`), `navigate` (`:1689`), `eval_with_callback` (`:1929`)
- `Manager::get_webview` and `webviews` need `unstable` (`lib.rs:562-573`).
- **Z-order:** I found no z-order API for child web views in tauri `src/webview/mod.rs` (searched for z_order, set_above, bring_to_front). The only Tauri-level controls are `hide`/`show`, which map to `setHidden` (`wry-0.55.1/src/wkwebview/mod.rs:1030-1033`).
  - Native re-ordering through `with_webview` plus `addSubview:positioned:relativeTo:` would let the chat view sit under transparent DOM overlays and stay visible, as Ghostty does.
  - That only works if the main WKWebView is transparent, which today is set only when a Ghostty view is created (`libghostty_view.m:99-101`).
- **Bounds:** `set_bounds` takes logical points from the parent view's top-left (`wry-0.55.1/src/wkwebview/mod.rs:1012-1028`).
- **Focus:** wry `focus()` = `makeFirstResponder(webview)`; `focus_parent()` = `makeFirstResponder(ns_view)` (`:1035-1049`).
- **No-Rust option:** JS `new Webview(...)` calls `plugin:webview|create_webview`, which uses `add_child` under `unstable` (`tauri-2.11.5/src/webview/plugin.rs:131-160,230-253`). It needs `core:webview:allow-create-webview`, set-position/size, hide/show and focus permissions.
  - It cannot set `on_navigation`. Use Rust commands for anything beyond step 11.

**Capability**

- Today: `"local": true, "windows": ["main"]` (`studio/src-tauri/capabilities/studio-main.json:5-6`).
- `windows` grants the capability to all web views of a matching window, whatever `webviews` says. `webviews` matches by web view label (`tauri-utils-2.9.3/src/acl/capability.rs:150-174`).
- Resolution allows a command if `webviews` matches the web view label **or** `windows` matches the window label (`tauri-2.11.5/src/ipc/authority.rs:439-470`).
- **Change:** delete `"windows": ["main"]` and add `"webviews": ["main"]`. The main web view of a config window carries the window's label.

**Step 12: expected result, with the reasons**

- The IPC bootstrap and invoke key are injected into every web view, remote pages included (`tauri-2.11.5/src/manager/webview.rs:122,157-223,528-532`). So `__TAURI_INTERNALS__` will exist in the T3 page.
- **Origin:**
  - A URL counts as local if it uses the `tauri://` protocol, can be made relative to the dev URL or `frontendDist`, or uses a registered custom scheme (`webview/mod.rs:1698-1730`).
  - `make_relative` needs the same scheme, host **and port** (`url-2.5.8/src/lib.rs:516-524`).
  - T3 on `127.0.0.1:<t3port>` is therefore Remote, both against the dev URL `127.0.0.1:5174` and against `tauri://localhost` in packaged builds.
- `on_message` enforces the ACL whenever the origin is remote (`webview/mod.rs:1786-1823`).
- Expected outcome: the call is refused even before the capability change, with a "not allowed … URL: http://127.0.0.1:…" message in debug builds.
- **Exceptions:**
  - The `FETCH_CHANNEL_DATA` command bypasses this check (`:1824`).
  - If the chat view ever navigates to `tauri://localhost/`, `ticketrydoc:` (a registered custom scheme, `run.rs:183-186`), or the dev URL, it becomes **local**. It would then be granted by `windows: ["main"]` but not by `webviews: ["main"]`.
  - So make both changes: narrow the capability, and add `on_navigation` restricted to the T3 origin.

**Step 11: storage facts**

- `data_directory` has no reference in `wry-0.55.1/src/wkwebview/mod.rs` (searched, 0 matches), so it has no effect on macOS.
- Named stores need macOS 14 or later; below that, wry uses `defaultDataStore` (`:221-243`).
- In dev, the main page and T3 differ only by port and share the default store. Cookies are not port-isolated, so a T3 cookie set from `127.0.0.1` is also sent to Ticketry's dev origin.
- `MUXED_DATA_DIR` and `--temp-sqlite` do not reset WebKit storage. That is inferred from the store selection above; where the default store lives on disk for an unbundled dev binary was not checked.

---

## 4. `bun run desktop:dev`

**Launch chain**

- Root `package.json:26` runs `bun run --cwd studio desktop:dev`.
- `studio/package.json:11` (`predesktop:dev`) runs `edition-preflight` and `libghostty:prepare`.
- `studio/package.json:15` runs `node scripts/desktop-dev.mjs`.
- That runs `tauri dev --no-watch [--features edition-core] --config <json>` (`studio/scripts/desktop-dev-launch-plan.mjs:4-6`).
- Vite runs through `beforeDevCommand` on the first free port in 5174–5183 (`desktop-dev.mjs:136-157,238-240`).
- The build uses default features, so libghostty is on and the WebDriver is **off**. WebDriver needs the acceptance build from section 1.

**Isolation**

- `MUXED_DATA_DIR` defaults to `~/.config/<defaultDataDirectoryName>-development/<worktree-basename>-<sha16>` (`desktop-dev.mjs:39-69`).
- tmux socket: `muxed-dev-<sha16>` (`:71-77`).
- Options (`:159-173`):
  - `--temp-sqlite`: a temporary profile, removed on exit (`:198-215,363-367`);
  - `--production-data`: real data.
- Environment (`desktop-dev-launch-plan.mjs:12-28`): `MUXED_DATA_DIR`, `MUXED_DEVELOPMENT_LOG_PATH`, `MUXED_STARTUP_TRACE_ID`, `MUXED_ENABLE_LOCAL_POSTGRES=true`, `MUXED_TMUX_SOCKET`, and optionally `MUXED_FORCE_SQLITE`.
- Bundle identifier: `com.ticketry.desktop.dev` (`desktop-dev.mjs:242-243`).
- Per CLAUDE.md, development launches never register the global MCP server.

**Run gate:** does not apply. The user's run-gate rule covers Open Drive only.

**Build time:** no measurement found.

- Proxies:
  - CI allows 30 minutes for `test:e2e:desktop`, including a cold debug build (`.github/workflows/ci.yml:83-84`), and 45 minutes for the subtree job (`:190`).
  - `~/.cargo/config.toml` sets `[build] jobs = 4`.
  - This worktree has no `node_modules` and no `studio/src-tauri/target`, so the first `bun install` and build are cold.
  - Auto-memory: cargo and bun need `PATH=/opt/homebrew/bin`.

---

## Throwaway patch sketch (one commit, not for merge)

1. **Cargo:** `studio/src-tauri/Cargo.toml:137` becomes `tauri = { version = "=2.11.5", features = ["unstable"] }`.
2. **Baseline:** run `bun run desktop:dev` with no child. Check Ghostty focus and the overlay flip, since section 3 explains why these can change.
3. **Unblock the main page (section 0):** in the files listed there, `tauri::WebviewWindow` becomes `tauri::Webview` (`handy.rs` uses the generic `Webview<R>`), and `desktop_pick_folder` uses `.set_parent(&window.window())`.
4. **New module** `studio/src-tauri/crates/app/ticketry-desktop/src/desktop/chat_webview_spike.rs`:

```rust
use tauri::{LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewBuilder, WebviewUrl};
use crate::native_terminal::NativeTerminalFrame;

fn main_only(w: &Webview) -> Result<(), String> {
    (w.label() == "main").then_some(()).ok_or("main web view only".into())
}
// Same CSS-px -> point mapping idea as muxed_ghostty_view_set_frame (zoom-safe).
fn to_points(main: &Webview, f: &NativeTerminalFrame)
    -> Result<(LogicalPosition<f64>, LogicalSize<f64>), String> {
    let scale = main.window().scale_factor().map_err(|e| e.to_string())?;
    let size = main.size().map_err(|e| e.to_string())?.to_logical::<f64>(scale);
    let (sx, sy) = (size.width / f.viewport_width, size.height / f.viewport_height);
    Ok((LogicalPosition::new(f.x * sx, f.y * sy), LogicalSize::new(f.width * sx, f.height * sy)))
}
fn chat(main: &Webview, label: &str) -> Result<Webview, String> {
    if !label.starts_with("t3-chat-") { return Err("bad label".into()); }
    main.get_webview(label).ok_or("no such chat".into())
}

#[tauri::command]
pub fn chat_spike_open(webview: Webview, label: String, url: String, frame: NativeTerminalFrame)
    -> Result<(), String> {
    main_only(&webview)?;
    if !label.starts_with("t3-chat-") { return Err("bad label".into()); }
    let target: Url = url.parse().map_err(|e: tauri::Error| e.to_string()).or_else(|_| url.parse::<Url>().map_err(|e| e.to_string()))?;
    let origin = target.origin();
    let (pos, size) = to_points(&webview, &frame)?;
    let builder = WebviewBuilder::new(&label, WebviewUrl::External(target))
        .on_navigation(move |u| u.origin() == origin);      // keeps it Remote (step 12)
    // no .auto_resize(): the page republishes frames like useNativeViewerFrameSync
    webview.window().add_child(builder, pos, size).map(|_| ()).map_err(|e| e.to_string())
}
#[tauri::command] pub fn chat_spike_place(webview: Webview, label: String, frame: NativeTerminalFrame) -> Result<(), String> {
    main_only(&webview)?; let (p, s) = to_points(&webview, &frame)?;
    let c = chat(&webview, &label)?; c.set_position(p).and(c.set_size(s)).map_err(|e| e.to_string())
}
#[tauri::command] pub fn chat_spike_set_visible(webview: Webview, label: String, visible: bool) -> Result<(), String> {
    main_only(&webview)?; let c = chat(&webview, &label)?;
    if visible { c.show() } else { let _ = webview.set_focus(); c.hide() }   // move first responder off first, as hide does at libghostty_view_bridge.m:160-161
        .map_err(|e| e.to_string())
}
#[tauri::command] pub fn chat_spike_focus(webview: Webview, label: Option<String>) -> Result<(), String> {
    main_only(&webview)?;
    match label { Some(l) => chat(&webview, &l)?.set_focus(), None => webview.set_focus() }.map_err(|e| e.to_string())
}
#[tauri::command] pub fn chat_spike_close(webview: Webview, label: String) -> Result<(), String> {
    main_only(&webview)?; chat(&webview, &label)?.close().map_err(|e| e.to_string())
}
// chat_spike_probe (section 1(b)): url(), hidden, firstResponder ownership, subview indices; JS via eval_with_callback.
```

   (Parse `url` with `url.parse::<Url>()`; the fallback chain above is only a placeholder.)

5. **Wire it up:**
   - Add the five or six commands to the `native_invoke_handler!` list (`run.rs:28-66`) and to `build.rs:15-57`.
   - Add `allow-chat-spike-*` entries to `studio-main.json`.
   - In `on_page_load` (`run.rs:190-194`), close every `t3-chat-*` web view on main's `PageLoadEvent::Started`. Otherwise a main page reload leaves orphan chat views on top.
   - The public API contract test (`studio/src-tauri/tests/public_api/desktop_macro_exports.rs`) may need the new `__cmd__` exports. It is acceptable for that test to fail in a throwaway.
6. **Capability:** in `studio/src-tauri/capabilities/studio-main.json`, replace `"windows": ["main"]` with `"webviews": ["main"]`. Run step 12 once before this change and once after.
7. **Frontend:** a throwaway `studio/src/features/chat-spike/ChatSpikeHost.tsx`.
   - A placeholder `div` with a ref.
   - Measure it with `clippedNativeTerminalFrame` and call `chat_spike_open` once.
   - Re-place it on ResizeObserver, `resize`, `scroll`, `onMoved` and `onScaleChanged`, as `useNativeViewerFrameSync` does.
   - Hide when the tab is inactive, when `useModalOcclusionActive()` is true, or when any `WEBVIEW_OVERLAY_SELECTOR` element is present.
     - Hiding is the only Tauri-level way to let DOM overlays show (no z-order API found).
     - Record in step 14 how that looks next to Ghostty's lower-but-visible behaviour.
   - Mount it from a temporary tab or route. A dev-only hard-coded T3 URL is enough.
8. **Step 14 observation:** with chats A and B and a Ghostty tab open, call `chat_spike_probe` from main's Web Inspector console after each switch or overlay. Record:
   - first-responder owner;
   - visible chat label and URL;
   - subview order.
   Optionally fork the wdio plugin (section 1(c)) to automate it.

## Plan corrections to carry back

- **Section 4 Ticketry table:** add the `is_webview_window` effect from section 0, and the fact that `unstable` changes how the main web view is composed (section 3).
- **Section 6:** gate commands on the web view label. Move from `WebviewWindow` command arguments to `Webview`.
- **The review's capability claim is confirmed** (`capability.rs:150-174`). The remote-origin ACL check refuses T3's calls independently of it.
