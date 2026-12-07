# Phase 0C step 13: inputs for hiding T3's sidebar and header (t3@0.1.14, commit d0773a65)

All paths are relative to the T3 checkout at `d0773a65`. Nothing was run and no file was modified.

## Two corrections to the plan

**1. The chat header does have a stable marker.** Section 4 of the plan says "No stable marker found for the chat header." That is wrong. The header is `<header data-chat-header …>` at `apps/web/src/components/ChatView.tsx:3810-3812`.

T3's own code also relies on this attribute:
- `apps/web/src/index.css:1525-1573` (theme rules)
- `apps/web/src/components/ThreadTerminalDrawer.tsx:157,1884` (`querySelector("[data-chat-header]")`)

The D4 stop condition ("No selector hides the header reliably") is therefore probably met by stock T3.

**2. The sidebar row in section 4 cites the wrong lines.**
- The desktop sidebar root is `apps/web/src/components/ui/sidebar.tsx:400-409`: `data-slot="sidebar"`, `data-side`, `data-state`, `data-collapsible`, `data-collapsible-mode`, `data-variant`, and `inert` when collapsed.
- The mobile sidebar root is `sidebar.tsx:358-368`: a sheet popup with `data-slot="sidebar"` and `data-mobile="true"`.
- `sidebar.tsx:338` is the `collapsible="none"` branch. T3 does not use it here, because `AppSidebarLayout.tsx:488` passes `collapsible="offcanvas"`.
- `sidebar.tsx:146-148` is a focus helper (`moveFocusOutOfCollapsingSidebar`), not where the marker is defined.
- `sidebar-wrapper` at `:260` and the storage key at `AppSidebarLayout.tsx:480` are cited correctly.

## Sidebar

### Elements and markers

There is exactly one `<Sidebar>` instance in the app, at `apps/web/src/components/AppSidebarLayout.tsx:486-507`. All other sidebar files only use `SidebarInset`.

| Element | Marker | Where |
|---|---|---|
| Wrapper (`SidebarProvider` div) | `data-slot="sidebar-wrapper"`, `data-sidebar-state="expanded\|collapsed"` | `sidebar.tsx:253-260` |
| Desktop root | `data-slot="sidebar"`, `data-side="left"`, `data-state`, `data-collapsible`, `data-collapsible-mode="offcanvas"`, `data-variant="sidebar"`; `inert` when collapsed | `sidebar.tsx:400-409`, `:325` |
| Gap (layout spacer, inside the root) | `data-slot="sidebar-gap"`; width becomes 0 when collapsed (`group-data-[collapsible=offcanvas]:w-0`) | `sidebar.tsx:410-421`, `:414` |
| Container (fixed, slides offscreen when collapsed) | `data-slot="sidebar-container"` | `sidebar.tsx:422-435`, `:427` |
| Inner | `data-slot="sidebar-inner"`, `data-sidebar="sidebar"` | `sidebar.tsx:437-441` |
| Rail | `data-slot="sidebar-rail"`, `data-sidebar="rail"` | `sidebar.tsx:735-736` |
| Restore edge (fixed handle at the left edge, shown when collapsed) | `data-slot="sidebar-restore-edge"` and `data-slot="sidebar-restore-handle"` | `sidebar.tsx:446-448,554-568` |
| Toggle button (fixed, top-left, outside the sidebar) | wrapper `data-sidebar-control=""`; button `data-slot="sidebar-trigger"`, `data-sidebar="trigger"` | `AppSidebarLayout.tsx:388-396`; `sidebar.tsx:463-464` |
| Main area | `<main data-slot="sidebar-inset">` | `sidebar.tsx:782-791` |
| Mobile root (below 768px, rendered in a portal) | `data-slot="sidebar"`, `data-mobile="true"` | `sidebar.tsx:358-368` |

Notes on the markers:
- `data-app-sidebar`, `role="navigation"`, `aria-label` and `data-workspace-area="sidebar"` (`AppSidebarLayout.tsx:489-492`; `lib/workspaceFocus.ts:15-21`) are not on the root. They are spread onto `sidebar-container` (`sidebar.tsx:435`), or onto the inner div on mobile (`:388`). Hiding `[data-app-sidebar]` would therefore leave the gap in place, so target `[data-slot="sidebar"]`.
- On mobile, the sidebar's `data-slot="sidebar"` replaces the sheet's own `data-slot="sheet-popup"`, because the props are spread after it (`components/ui/sheet.tsx:110-113`).
- The mobile sheet's backdrop uses the generic `data-slot="sheet-backdrop"` slot (`sheet.tsx:26`), which other sheets share.

The main area needs no change. The app uses the default `variant="sidebar"` (`sidebar.tsx:305`), and the margin and rounding rules apply only when `peer-data-[variant=inset]` (`sidebar.tsx:787`).

### localStorage key and value

| Fact | Where |
|---|---|
| Key: `chat_thread_sidebar_open` | `AppSidebarLayout.tsx:480` |
| Value is JSON through `Schema.fromJsonString(Schema.Boolean)`, so the stored string is `false` or `true` | `sidebar.tsx:133-136`; `hooks/useLocalStorage.ts:43-45,59-62` |
| Read only once, when the store is created; nothing listens for storage events | `sidebar.tsx:162-166,219` |
| Toggling writes the new value back (e.g. `true`) | `sidebar.tsx:182` |
| Below 768px the stored value is ignored: the mobile branch uses `openMobile`, which starts `false` and is never saved | `sidebar.tsx:127,165,218,234` |

What this means for Ticketry:
- `localStorage.setItem("chat_thread_sidebar_open","false")` must run in a document-start init script on every load. Writing it after the app has loaded does nothing until the next reload.
- Both chat views share one origin, and therefore one copy of this key. If a user presses `mod+b` in chat A, the key becomes `true` and chat B opens expanded on its next load.

When the stored value is `false`, collapsing already makes the root inert (`:404`), sets the gap to `w-0` (`:414`) and moves the container offscreen (`:427`). Three things stay visible:
- the fixed toggle button `[data-sidebar-control]`;
- the restore edge, which appears because `collapseOnResize: true` (`AppSidebarLayout.tsx:494`; `sidebar.tsx:446`);
- the `mod+b` shortcut, which re-expands the sidebar (`AppSidebarLayout.tsx:334-379`).

The CSS below covers all three regardless of the stored value.

There is no URL or setting that removes the sidebar. `showSidebar` is false only on `/welcome` (`routes/__root.tsx:188,225`). The `_chat` routes have no `validateSearch` (`grep validateSearch routes/` lists none of `_chat.$environmentId.$threadId`, `_chat.tsx` or `__root.tsx`).

## Chat header

| Fact | Where |
|---|---|
| `<header data-chat-header>`, a stable data attribute that T3 also queries itself (see the correction above) | `ChatView.tsx:3810-3812` |
| Header contents: the breadcrumb (`ariaLabel` "Thread breadcrumb"), a "New thread in {project}" button, an "Open parent thread" button, and the thread-title menu button (`aria-haspopup="menu"`, `data-thread-title-chevron`). All the labels are translated through `gt`, so selectors on them are fragile. | `components/chat/ChatHeader.tsx:281-292,326,379-393` |
| The parent column `[data-chat-column]` sets `--chat-header-height` as an inline style. Overriding it needs `!important`. Embedded mode sets it to `0px`. | `ChatView.tsx:3800-3805` |
| The timeline minimap reads that variable | `components/chat/TimelineMinimap.tsx:134` |
| ChatView has an internal `embedded` mode that drops the header. It is used only by side and workflow panes (`SideThreadPane.tsx:217`, `WorkflowThreadPane.tsx:81`), and no URL reaches it. This supports the plan's "no embed mode" fact. | `ChatView.tsx:481-491,571-573,3786,3809` |
| Panel controls (terminal, right panel, maximize) live in `[data-workspace-titlebar-controls]`, which is `position: fixed` (`[data-panel-layout-controls]` inside). They render inside the header normally (`ChatView.tsx:3832`). When the right panel is present they render outside it, at the content root (`ChatView.tsx:3793`, `rightPanelControlsAtRoot` at `:1299`), and then they survive a hidden header. | `components/chat/PanelLayoutControls.tsx:96-97,207-212,253-259` |
| The terminal drawer measures the header's `offsetHeight`, which is 0 when the header is hidden by `display:none` | `ThreadTerminalDrawer.tsx:157,1884` |

## Every way to leave the current thread

Default keybindings are in `packages/shared/src/keybindings.ts:59-158`.

**Keyboard:**

| Shortcut | Command | Handler / note |
|---|---|---|
| `mod+k` (when `!terminalFocus`) | `commandPalette.toggle` | `shortcuts/commandPaletteCommands.ts:118`. The palette is mounted around the whole app shell (`routes/__root.tsx:223`) and lists threads, projects, settings and new-thread entries (`components/CommandPaletteThreadItems.tsx`, `CommandPaletteProjectItems.tsx`, `CommandPaletteSettingsItems.tsx`; individual items not traced). |
| `mod+p`, `mod+shift+f` | file picker, project search | `commandPaletteCommands.ts:119-120`, same palette |
| `mod+n`, `mod+shift+o` | `chat.new` | `shortcuts/chatRouteCommands.ts` (the handler map starts around `:141`); may open the palette in "new-thread-in" mode |
| `mod+shift+n` | `chat.newLocal` | `chatRouteCommands.ts:116-120` |
| `mod+alt+n` | `chat.newWithoutProject` | `chatRouteCommands.ts` |
| `mod+shift+[` / `mod+shift+]` | `thread.previous` / `thread.next` | `components/Sidebar.tsx:3142-3191`. This runs inside `ThreadSidebar`, which stays mounted whether the sidebar is collapsed or hidden by CSS, so these keep working. |
| `mod+1` … `mod+9` | thread jumps | Gated on `isDesktop` (`packages/shared/src/keybindings.ts:141-145`). `isDesktop` equals `isElectron` (`apps/web/src/keybindings.ts:84-85`), which is `window.desktopBridge !== undefined` (`apps/web/src/env.ts:2`). **Inactive in a Tauri child web view**, as long as Ticketry never defines `window.desktopBridge`. |
| `mod+[` / `mod+]` (when `!terminalFocus`) | `navigation.back` / `forward` | `window.history.back()` / `forward()`, `AppSidebarLayout.tsx:153-176`. History before the thread (for example the sign-in page or the site root) can be reached. |
| `mod+u` | `usage.open` | Navigates to `/usage`, `commandPaletteCommands.ts:112-117` |
| `mod+shift+t` | `view.reopenClosed` | `components/ReopenClosedViewShortcut.tsx:383-398`. Whether it can change the route is not verified. |
| `mod+b` | `sidebar.toggle` | `AppSidebarLayout.tsx:334-379`; writes the key at `sidebar.tsx:182` |
| `mod+z` (when not in an editable field) | `thread.undo` | `AppSidebarLayout.tsx:236-295`. Undoing an archive "navigates" (comment at `:229-230`); not traced further. |
| Settings | none | There is no default settings shortcut. `open-settings` is only a desktop menu action through `desktopBridge` (`AppSidebarLayout.tsx:309-312`). Settings is reachable through the palette. |

**Clickable:**
- Header: "New thread in project", "Open parent thread", and the thread-actions menu (`ChatHeader.tsx:290-293,323-327,376-382`). These are gone once the header is hidden.
- Thread links inside messages: `components/chat/MarkdownThreadLink.tsx:96-111`, through `openLinkedThreadRead` with a `navigate` argument. Whether a link opens in the side panel or navigates the page is not verified.
- Related-thread control: `components/chat/ThreadRelationshipsControl.tsx:481,790,803` (`navigate(...)`).
- In-app "Open thread" toasts for other threads: `components/ThreadNotificationCoordinator.tsx:167-204`. A completion in chat B can raise a toast in chat A whose button moves A to B. These toasts need `inAppNotificationsEnabled`, which defaults to `false` (`packages/contracts/src/settings.ts:429`). In browser mode that setting is stored per origin in localStorage key `t3code:client-settings:v1` (`apps/web/src/clientPersistenceStorage.ts:5`; `localApi.ts:70-81`).
- OS notifications also navigate when clicked (`ThreadNotificationCoordinator.tsx:208-231`). `notificationMode` defaults to `"off"` (`settings.ts:426-428`).

**Automatic redirects to `/`:**
- A thread that is archived, deleted or missing redirects to `/` once the environment has any threads (`apps/web/src/threadRoutes.ts:50-60`; `ThreadRouteView.tsx:154-165`). If Ticketry archives a T3 thread when a run ends, its tab will bounce.
- A thread hidden by a sidebar tag filter redirects to `/` (`ThreadRouteView.tsx:132,232-233`).
- An off-shell thread is blocked while hiding is active (`:135-142,234-236`).

**One way to disable shortcuts on the server side.** Keybindings come from `<T3CODE_HOME>/userdata/keybindings.json` (`apps/server/src/config.ts:150-162`).
- Deleting a default does not stick: startup backfill re-adds any default whose command is missing (`apps/server/src/keybindings.ts:516-519,582`).
- Keeping the command with `when: "false"` disables it (`:508,517-518`; the late-default check `:540` also honours `when:"false"`).
- This applies to the whole environment, every client included, not just Ticketry's views.

**Option, not verified:** a document-start init script could add a window keydown listener in the capture phase that swallows `mod+k`, `mod+n` and the other navigation chords before T3's own listeners. T3's listeners are also on `window` in the capture phase (`AppSidebarLayout.tsx:371`; `Sidebar.tsx:3186`), and listeners added earlier fire first. Test this in 0C.

## Does `/<environmentId>/<threadId>` need anything else?

1. **Authentication.** `/_chat` redirects to `/pair` unless the session is `authenticated` (`routes/_chat.tsx:34-40`; `routes/__root.tsx:97`).
2. **Browser history in web mode.** The web build uses browser history and Electron uses hash history (`apps/web/src/appInit.tsx:268-269`), so the path form works. The server returns `index.html` for paths without a file extension and for files it cannot find (`apps/server/src/http.ts:782-797`).
3. **First-run wizard.** The wizard can redirect only from `/` (`components/onboarding/FirstRunGate.tsx:162-170`). On a direct thread URL the gate renders nothing until settings load and it decides (`:172-181`, 4 s timeout at `:32,153-160`). The bootstrap welcome navigation also runs only from `/` (`routes/__root.tsx:398-400`).
4. **Environment selection.** No environment picker is needed, but `environmentId` must be an enabled entry in the environment catalog, or the page shows "Thread unavailable" (`state/presentation.ts:52-68`; `ThreadRouteView.tsx:230-231,261-278`). The primary environment's id is served at `GET /.well-known/t3/environment` (`packages/contracts/src/environmentHttp.ts:586-589`; schema `environment.ts:241-249`).
5. **Optional `?prompt=` parameter.** On a thread URL it puts a prompt into the composer, then removes the parameter from the URL (`components/promptLinks/ThreadLinkPrompt.tsx:26-50`; mounted from `routes/_chat.tsx:17-19`).

## Browser APIs that may fail inside a WKWebView child web view

Platform behaviour has not been checked; these are things to test in 0C.

| API | Finding |
|---|---|
| Service worker | Not found: `grep serviceWorker` returns no hits in `apps/web/src`, `index.html` or `vite.config.ts`. `index.html:12` links `manifest.webmanifest` (`public/manifest.webmanifest`) without registering a worker. |
| SharedWorker | Not found: `grep "new SharedWorker"` returns no hits in `apps/web/src` or `packages`. |
| Clipboard | `navigator.clipboard` appears in about 18 files. Copying goes through `hooks/useCopyToClipboard.ts`, which shows "Clipboard API is unavailable" or "Failed to copy" messages (`:17-28,54,68,81,95`). Rich copy checks for `ClipboardItem` first (`components/chat/MarkdownTable.tsx:45`; `MarkdownFileLink.tsx:230`). Failures degrade with a message rather than breaking the page. |
| `window.open` | Used for external links when `desktopBridge` is absent (`apps/web/src/localApi.ts:38-39`), and in `McpAppFrame.tsx:322` and `ProviderAuthenticationSection.tsx:157`. The child web view needs a new-window handler, or these links silently do nothing. |
| Notification | Checked with `typeof Notification === "undefined"` before use (`ThreadNotificationCoordinator.tsx:211`). Asking for permission happens only in Settings (`components/settings/NotificationSettings.tsx:54`). |
| getUserMedia (voice input) | `speech/requestMicrophone.ts:9,15`, checked first at `speech/useEnvironmentSpeechInput.ts:527`. Needs the WKWebView media permission. |
| IndexedDB | `connection/storage.ts:166-175` (checks `typeof indexedDB`), `cloud/dpop.ts:41`, `browserHistoryStore.ts:319` |
| BroadcastChannel | `browserHistoryStore.ts:496` |
| WebAssembly | `markdown/wordsHast.ts:107-109` (has a fallback), `terminal/ghostty/runtime.ts` |
| CSS / WebKit version | Tailwind `4.3.3` (`pnpm-workspace.yaml:87`; `apps/web/package.json:97,114`), `@property` (`index.css:6`), and no `build.target` in `apps/web/vite.config.ts:528-544` (Vite default). Tailwind v4 may need a newer WebKit than Ticketry's macOS 11.0 minimum. Check rendering on the oldest macOS in step 11. |
| Content Security Policy | The app's HTML gets only `frame-ancestors 'none'` and `X-Frame-Options: DENY` (`apps/server/src/http.ts:716-719,819-821`). No `style-src` or `script-src` is set, so an injected `<style>` or init script is not blocked by CSP. The `sandbox` policy at `http.ts:84-85,143-148` belongs to `assetResponseHeaders` (`:122`), which serves attachments, not the app page. |
| `window.desktopBridge` | Ticketry must never define it. Its presence switches T3 into Electron mode: hash history, desktop menu actions, `isDesktop` shortcuts, and desktop client-settings storage (`env.ts:2`; `appInit.tsx:269`; `localApi.ts:30,71`). |

## Draft selector file

```css
/* ticketry: t3-chat-chrome.css
 * Pinned to t3@0.1.14 (T3 Code commit d0773a65). Re-verify every selector on any T3 upgrade.
 * Pair with a document-start init script, run on every load:
 *   try { localStorage.setItem("chat_thread_sidebar_open", "false"); } catch {}
 *   // read once at sidebar.tsx:164; JSON boolean per useLocalStorage.ts:43-45
 */

/* --- Left sidebar, desktop layout (>= 768px) --- STABLE (data-slot / data-side) */
/* The root holds the gap and the container, so hiding it also removes the layout gap. */
[data-slot="sidebar-wrapper"] [data-slot="sidebar"][data-side="left"] { display: none !important; }
[data-slot="sidebar-gap"]          { width: 0 !important; }       /* belt and braces */
[data-slot="sidebar-restore-edge"] { display: none !important; }  /* fixed left-edge handle */
[data-sidebar-control]             { display: none !important; }  /* fixed top-left toggle */

/* --- Sidebar, mobile layout (< 768px, portal) --- STABLE marker, but see the gap below */
[data-slot="sidebar"][data-mobile="true"] { display: none !important; }
/* KNOWN GAP: its backdrop is the generic [data-slot="sheet-backdrop"], shared with every sheet,
 * and the sheet would still trap focus. Prefer blocking mod+b and keeping the tab >= 768px. */

/* --- Thread header --- STABLE (data-chat-header; T3 itself queries it) */
[data-chat-header] { display: none !important; }
[data-chat-column] { --chat-header-height: 0px !important; }   /* overrides the inline style at ChatView.tsx:3803 */

/* --- Panel controls (terminal / right panel / maximize) --- STABLE attribute; a product choice.
 * Inside the header they disappear with it. When a right panel is present they render
 * at the content root and stay visible. Uncomment to hide them in every case: */
/* [data-workspace-titlebar-controls] { display: none !important; } */
```

**Stable** (data attributes, several of which T3's own code or CSS queries):
- `data-slot="sidebar-wrapper" | "sidebar" | "sidebar-gap" | "sidebar-container" | "sidebar-restore-edge"` (queried at `sidebar.tsx:146-148,509-512,612-627`; `browser/BrowserSurfaceSlot.tsx:87`; `components/chat/ChatCanvas.tsx:17`)
- `data-side`, `data-mobile`
- `data-sidebar-control`
- `data-app-sidebar` (styled at `index.css:1292,1612,1650`; it sits on the container, not the root)
- `data-chat-header`, `data-chat-column` (`lib/workspaceFocus.ts:41`; `ThreadTerminalDrawer.tsx:148`)
- `data-workspace-titlebar-controls`, `data-panel-layout-controls`

**Fragile, do not use:**
- every `aria-label` (translated by `gt`, e.g. `AppSidebarLayout.tsx:406,492`; `ChatHeader.tsx:282,292,379`);
- `role="navigation"` / `role="region"` (generic);
- Tailwind class names (generated, e.g. `group/sidebar-wrapper`, `h-[var(--workspace-topbar-height)]`);
- the `--workspace-*` CSS variables (`index.css:131-168`).

## What remains after the CSS (for step 13's "what still lets the user leave")

The CSS removes the sidebar, the header and their visible buttons. It does not stop:
- the palette (`mod+k`, `mod+p`, `mod+shift+f`);
- new thread (`mod+n`, `mod+shift+o`, `mod+shift+n`, `mod+alt+n`);
- previous/next thread (`mod+shift+[` / `mod+shift+]`);
- history (`mod+[` / `mod+]`);
- `/usage` (`mod+u`);
- `mod+b`, which writes `true` to the shared key;
- thread links in messages and the related-thread control;
- "Open thread" toasts, if the user turns them on;
- the redirect to `/` when a thread is archived or deleted.

The ways to close these are:
- server keybindings with `when:"false"` (environment-wide);
- a capture-phase key filter in the init script (not verified);
- a navigation policy in the child web view that refuses any in-app route other than the assigned thread. This one was not looked at in T3, so it is untested.