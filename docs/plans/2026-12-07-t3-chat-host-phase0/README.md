# Phase 0 evidence: T3 chat host

Evidence for [the plan](../2026-12-07-t3-chat-host-plan.md), section 5.
Gathered 2026-12-07 on macOS 27.2.1 (arm64), against T3 Code `t3@0.1.14`
run from a scratch `T3CODE_HOME`. Nothing in this folder is product code.

Status: **0A, 0B and 0C done** (0C on macOS 27 only, in a standalone Tauri spike; see the end of this file).

## What is in this folder

| Path | What it is |
|---|---|
| `frames/*.ndjson` | Every HTTP and WebSocket frame the probe client sent and received, one JSON object per line, in order. Bearer tokens, WebSocket tickets and sign-in tokens are replaced by `<bearer>`, `<ws-ticket>` and `<redacted>`. Probe credentials are fake labels (`cred-run-A-0001`) or `<redacted>`. |
| `snapshots/*.json` | Thread snapshots (`GET /api/orchestration/threads/:id`) saved at the moments the status table below describes. |
| `probes/` | The throwaway scripts: `t3rpc.mjs` (HTTP and WebSocket client), `launch.mjs`, `g2-launch.mjs`, `dispatch*.mjs`, `status.mjs`, `settings.mjs`, `identity-mcp.mjs` (the identity probe MCP server), and `t3w.sh` (the guard that refuses to run `t3` without the scratch home). They read the bearer token from a scratch file that is not committed. |
| `spike0c/` | The 0C standalone Tauri app (Ticketry's pinned Tauri versions, `unstable`), its per-run JSON reports and two screenshots. See "0C" below. |
| `chrome/` | The chat chrome CSS and document-start init script, tagged `t3-0.1.14` (step 13's output). |
| `source-reports/` | Source readings of T3 at the release and of Ticketry at this branch, each followed by an adversarial re-check (`verify_*`). Cited below by file name. |

The frame files map to steps as follows: `smoke` (0A.4 first contact),
`g2` and `g2-kill` (G2), `status` (0A.5), `stop` (stop, archive, delete),
`kill` (0A.6), `0b` and `0b-folder` (0B.7 to 0B.9), `g1b` (G1 candidate A″).

## 0A — the release and its control surface

### 1. The release

| Fact | Value |
|---|---|
| Archive | `t3-0.1.14-darwin-arm64.tar.gz`, downloaded from the GitHub release |
| sha256 | `3c81a83ff430ab595097d573b78adeb4b2106b981bba0ea1f8d138af7c7260ab`. Matches both the release's `SHA256SUMS` and the plan. |
| npm provenance commit | `d0773a6540ff5095c0713b32a2dfeca3b8823815` |
| Commit the binary was built from | Most likely `c0eed732`, the commit tagged `v0.1.14` (48 commits before `d0773a65`). The binary contains migration 130 (`CleanMessageSearchIndex`) and not migration 131, which exists only at `d0773a65`. The release workflow builds the nightly ref and records its own head as provenance. Every T3 line the plan cites is identical at both commits. (`source-reports/read_recheck-release-table.md` §0) |
| Migration level | 130 |
| Orchestration protocol | 2. HTTP sends header `x-t3-orchestration-protocol: 2`. The WebSocket takes query parameter `orchestrationProtocol=2` instead; without it the upgrade gets HTTP 426. |
| Server version reported | `0.1.14` (`userdata/server-runtime.json`) |

### 2. Starting it

- The root command `t3` starts the server. It printed
  `Listening on http://127.0.0.1:47313` and a one-time admin sign-in URL
  (`/pair#token=…`) on stdout. **Stdout carries a credential**; Ticketry's
  log capture must treat it as secret.
- `t3 serve` is the better sidecar command. It forces no-browser and
  no-project-bootstrap whatever the inherited environment says, and skips the
  friendly preflight but still takes the ownership lock
  (`source-reports/verify_recheck-later-commit-facts.md` §6).
- Nothing was written under `~/.t3`. While the sidecar ran, `lsof` showed no
  open file under `~/.t3`. Changes seen there came from the user's own T3 app.
  No LaunchAgent appeared.
- The HTML page sends `content-security-policy: frame-ancestors 'none'` and
  `x-frame-options: DENY`. It sets no `script-src` or `style-src`, so injected
  styles and init scripts are not blocked.
- Session cookie: `t3_session_<port>_<sha256(stateDir)[0:12]>`. Seen as
  `t3_session_47313_<hash>`. Auth policy `loopback-browser`. Accepted methods:
  browser-session-cookie, bearer-access-token, dpop-access-token.

### 3. Re-check of facts read at the later commit

All confirmed at the release, with these changes
(`source-reports/verify_recheck-later-commit-facts.md`):

- **Environment variables.** All eight exist. `T3CODE_TELEMETRY_ENABLED` is
  parsed by the analytics service, not the CLI config. Also strip
  `VITE_DEV_SERVER_URL` when spawning from Ticketry's development
  environment: if inherited, T3 moves its state to `<home>/dev`.
- **Ownership lock.** `<T3CODE_HOME>/userdata/server-owner.sqlite`, an
  exclusive SQLite transaction held for the server's life. A second server on
  the same home exits with code 78.
- **Cookie.** HttpOnly, `Path=/`, `SameSite=Lax`, `Secure` only over https,
  `Expires` 30 days, no `Max-Age`. **The port is part of the cookie name.** A
  sidecar that changes port between restarts loses every signed-in web view.
  Keep one stable port per home.
- **Managed policy.** System-wide, and on macOS there is a second source: the
  configuration profile `/Library/Managed Preferences/com.t3tools.t3code.plist`.
  Both present means T3 refuses to start.
- **`t3 service install`.** Writes `~/Library/LaunchAgents/com.t3tools.t3code.service.plist`
  with a fixed per-user label, whatever the home. Never run it for the
  sidecar: it would collide with the user's own T3 service.
- **Outside the home.** The Node compile cache can go to
  `$TMPDIR/t3code/compile-cache`.
- **CLI in a linked git worktree.** Bare `t3 pair` uses `<worktree>/.t3` and
  ignores `T3CODE_HOME`. Pass `--base-dir` as well on every CLI call.

### 4. Launch by protocol — **G2 passed**

Recipe (frames in `frames/g2.ndjson`):

1. `t3 auth session issue --json` gives a bearer token (30-day default).
2. `POST /api/auth/websocket-ticket` with `authorization: Bearer …` gives
   `{ticket, expiresAt}`, valid for 5 minutes.
3. Open `ws://127.0.0.1:<port>/ws?orchestrationProtocol=2&wsTicket=<ticket>`.
4. Send `{"_tag":"Request","id":"1","tag":"orchestration.launchThread","payload":{…},"headers":[]}`.
   The reply is `{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":{threadId, projection, resumed, sequence}}}`.
   Failures are `exit._tag:"Failure"` with `cause:[{_tag:"Fail"|"Die",…}]`.
   Streams arrive as `Chunk` frames, which the client acknowledges with `Ack`;
   the client answers `Ping` with `Pong`.

`launchThread` payload: `commandId`, `threadId`, `projectId`, `title`,
`modelSelection {instanceId:"claudeAgent"|"codex", model}`, `runtimeMode`,
`interactionMode`, `workspaceStrategy` (required), and
`initialMessage {messageId, text, attachments:[]}`.

| Test | Result |
|---|---|
| Send the identical request twice | Second reply `resumed:true`, same `sequence`. One thread, one user message, one run. |
| Kill the client after sending, before reading any frame | The thread launched and completed. It is found by its pre-chosen id. Resending the identical request adopts it (`resumed:true`). (`frames/g2-kill.ndjson`) |
| Same `threadId`, new `commandId` | Refused: `OrchestratorThreadAlreadyExistsError`, `threadIdTaken:true`. No second prompt. |
| `message.dispatch` resent with the same `commandId` | Idempotent: same sequence, no second message. |
| `message.dispatch` with the same `messageId` but a new `commandId` | **A second run was created.** `messageId` does not deduplicate. Ticketry must persist the `commandId` before it dispatches and reuse it on retry. |

`message.dispatch` requires `createdBy` (`user|agent|system`),
`creationSource` (`web|mobile|mcp|provider|server`), `commandId`, `threadId`,
`messageId`, `text`, `attachments` and `dispatchMode` (`start_immediately`,
`queue_after_active`, `steer_active`, `restart_active` or `defer_start`).

**Stop, archive, delete** (`frames/stop.ndjson`, `snapshots/stop-*.json`):

- `thread.stop` and `run.interrupt` both leave the active run `interrupted`.
  The thread and its provider session stay `ready`. **Nothing on the thread
  records that it was stopped**, and stopping an idle thread leaves no mark at
  all. A user can keep chatting afterwards.
- `thread.archive` sets `archivedAt`. T3's web client redirects an archived
  thread's page to `/` (`source-reports/read_web-chrome.md`, "Automatic
  redirects").
- `thread.delete` makes the snapshot return 404 `thread_not_found`.
- So Ticketry's "run ended" cannot be read from T3. Ticketry must record it
  itself, and decide whether ending also archives (which bounces the tab).

### 5. Status by snapshot

`GET /api/orchestration/threads/:id` with the protocol header returns
`{snapshotSequence, projection:{thread, runs, attempts, nodes, providerSessions, providerThreads, runtimeRequests, messages, turnItems, …}}`.
T3 run ids are deterministic: `run:thread:<threadId>:ordinal:<n>`. The thread
projection has no thread-level status; the shell snapshot
(`GET /api/orchestration/shell`) has `ThreadShell.status`.

| Situation | What the snapshot shows | File |
|---|---|---|
| Turn running | run `running` | `snapshots/two-th-two.json` |
| Waiting on a question | run `running`; `runtimeRequests[]` with `kind:"user_input"`, `status:"pending"`; node `user_input_request` waiting | `snapshots/question-th-quest.json` |
| Waiting on an approval (Claude `Write`) | run `running`; `runtimeRequests[]` with `kind:"file-change"`, `status:"pending"`; turn item `approval_request` waiting | `snapshots/approval-before-th-appro.json` |
| Approval answered | request `resolved` via `runtime-request.respond {requestId, decision}` | `snapshots/approval-after-th-appro.json` |
| Completed | run `completed` | |
| Interrupted | run `interrupted` | `snapshots/stop-th-inter.json` |
| Failed (bad model name) | run `failed` | |
| Two turns inside one poll interval | Both visible afterwards as ordinals 2 and 3 | `snapshots/two-th-two.json` |

- **"Needs you" must come from pending `runtimeRequests`, not from run status.**
  Run status stays `running` while waiting; `waiting` was not observed.
- Questions are answered with `runtime-request.respond {answers:{"<question>":"<choice>"}}`.
- Bash ran without approval in `approval-required` mode because the user's own
  `~/.claude` allow rules apply to T3-hosted Claude.

**Graceful stop during a pending approval** (SIGTERM, then restart): the run
became `cancelled`, the request `cancelled` with
`responseCapability:"not_resumable"` ("Provider session was closed before this
runtime request was resolved."), and the session stopped. No continuation run
was created. Stopping the sidecar with Ticketry therefore loses in-flight turns
and pending approvals (bears on Q3).

### 6. Kill mid-turn (SIGKILL), restart, continue — passed

(`frames/kill.ndjson`, `snapshots/kill-th-kill.json`)

- The orphaned agent processes exited within about 5 seconds through T3's
  watchdog.
- Restart recovery logged `terminalizedRuns:1`, `stoppedSessions:5`.
- Run 1 became `cancelled`. **T3 then added run 2 by itself**, with a
  `restart-continuation` message ("Continue where you left off…"), and ran it.
- A follow-up message queued behind it (`queuePosition:1`) and the chat
  continued.
- Ticketry's watcher must expect runs it did not start.

## 0B — identity and folder

### 7. What the agent can see

Probe: `probes/identity-mcp.mjs`, a stdio MCP server that records only its
`T3CODE_*` variable names (values only for thread, project, run and
environment ids), whether `PROBE_RUN_CREDENTIAL` is present with a sha256
prefix, its canonical cwd, and its parent and grandparent commands.

- Environment-wide servers set by WebSocket `server.updateSettings
  {patch:{mcpServers:{…}}}` reach both providers. There is no CLI for this.
  A patch that touches environment `mcpServers` needs provider-manage scope.
- **Claude** MCP children get `T3CODE_THREAD_ID` and inherit the server's
  `T3CODE_*` variables. Parent `claude`, grandparent `t3`.
- **Codex** runs one shared app-server for every thread, across projects. A
  server defined in T3's settings gets only its configured env and **no**
  `T3CODE_THREAD_ID` (seen absent in round 4; seen once present in an earlier
  round, so do not rely on it either way). Servers from the user's own
  `~/.codex/config.toml` do get it, per thread.
- **T3-hosted agents load the user's own configuration.** Claude listed the
  user's global `ticketry` and `ticketry-pocock` servers, a plugin server and
  every claude.ai connector on the account. Codex loads `~/.codex/config.toml`,
  which has `[mcp_servers.ticketry]`.
- A project-level server named `ticketry` replaces the user's global
  `ticketry` for threads in that project (the call reached the probe).
- `ps -E` on macOS 27 does not show another process's environment, so a
  credential in an MCP child's env is not readable by other users' processes.

### 8. Per-run credential — **G1 changed**

| Candidate | Result |
|---|---|
| **A** — one project-level `ticketry` entry, rewritten before each launch | **Fails.** Two concurrent threads in two projects each got their own credential, on both providers. After rewriting A→A2, new threads got A2 and old idle threads kept A through their still-live MCP child. **After a sidecar restart, the old threads got A2** — the newer run's credential — on both providers. T3 re-reads settings at every session prepare (`ProviderSessionManager.ts:804-806`), so a finished run's thread, resumed from the phone, acts as the newer run. |
| **A′** — one T3 project per Ticketry run: a non-git per-run folder registered with `--track <worktree>`, threads launched with `existing_worktree` into the real worktree, the credential `sensitive` in that project's `ticketry` entry | **Delivery and isolation pass** on both providers. Each received its run's credential; real cwd equals the worktree (`pwd -P` and a written file). Duplicate-path projects are refused, which is why the per-run folder is needed. Cost: the phone lists one T3 project per run. |
| **A″** — one disabled environment server per run (`ticketry-r<n>`, credential `sensitive`), switched on for that run's thread only by `thread.create {toolOverrides:{mcpServers:{"ticketry-r<n>":true}}}` | **Delivery and isolation pass** (`frames/g1b.ndjson`). Claude thread r1 saw `ticketry-r1` and got credential r1. Codex thread r2 got credential r2. A control thread in the same project saw neither. After removing `ticketry-r1` from settings and letting the session idle out, the r1 thread no longer had the server and its MCP child had exited. Cost: tool names become `mcp__ticketry-r<n>__…`. Gain: no extra T3 project per run, and threads can share the worktree's project. |
| **B** — credential in the transcript | Not tested. Weaker than assumed: under Codex a T3-defined bridge gets no thread id. |

Facts every candidate must live with:

- **T3 cannot revoke a running session's tools.** Tools are fixed when a
  session opens; `thread.tool-overrides.set` is refused while the thread has
  unfinished work. Removing a server reaches the thread only at its next
  session prepare (2-minute idle for resumable providers, or a restart).
  **Ticketry must invalidate the credential on its own side when the run
  ends.** T3 settings are only hygiene.
- **The user's global `ticketry` server stays visible** to T3-hosted Claude
  (and Codex, from `~/.codex/config.toml`). With A″ the per-run server has a
  different name, so the global one is visible beside it during the run, and
  alone after the run. With A′ the project entry hides it during the run but
  not after removal. Either way a T3-hosted agent can reach Ticketry's global
  authority unless Ticketry refuses global-mode calls that carry
  `T3CODE_THREAD_ID` (Claude children have it; Codex children of a user
  config server have it), or the sidecar's agents run with their own provider
  homes. This needs a decision before Phase 3.
- **A Claude MCP registration failure does not stop the session**
  (`ClaudeAdapterV2.ts:2030-2046`). Ticketry must check the server is present
  before relying on it, for example by waiting for the first authenticated
  handshake.

**Verdict: changed.** Stock T3 can deliver an individual per-run credential
(A′ and A″ both pass delivery and isolation). Still to test, and they need
Ticketry: refusal when one run claims another's id, loss of write authority
at run end through Ticketry-side revocation, `terminate_current_run`
idempotency, and the global-`ticketry` exposure above.

### 9. The agent's real folder — passed, with one strategy ruled out

(`frames/0b-folder.ndjson`, `snapshots/pwd-f-run-cx.json`)

| Strategy | Agent's canonical cwd |
|---|---|
| `{type:"root"}` | The project root |
| `{type:"existing_worktree", worktreePath}` | Exactly that worktree. `thread.worktreePath` matches. No branch rename runs when `branch` is omitted. |
| `{type:"worktree", baseRef}` | A folder T3 chooses (`<home>/worktrees/<repo>/t3-<hash>`) on a branch named from the prompt (`t3/call-ticketry-whoami`). **Must not be used.** |

For Codex, `providerSessions[].cwd` reports the shared app-server's cwd, not
the thread's. Use `thread.worktreePath`.

## 0C — the desktop tab, with two chats (macOS 27 only)

**How it was run.** A cold `bun install` plus a full Ticketry debug build
would not fit in the disk left (about 10 GiB free). So 0C ran in a standalone
Tauri app instead of `bun run desktop:dev`. That app is in `spike0c/`.

- **Pinned to Ticketry's versions.** It uses Ticketry's exact versions:
  Ticketry's `Cargo.lock`, so tauri 2.11.5, tauri-runtime-wry 2.11.4, wry
  0.55.1 and tauri-utils 2.9.3. It turns on the `unstable` feature.
- **What it does.** It opens one window, `main`. A local page draws a 40 px
  tab strip. Two child web views, `t3-chat-a` and `t3-chat-b`, are added with
  `Window::add_child` below the strip, and each loads a real T3 thread
  (`g1c-cl-r1` on Claude and `g1c-cx-r2` on Codex).
- **How it was driven.** A background thread drove each run with no person
  at the machine: `eval_with_callback` read the page state, and AppKit (via
  `with_webview`) read the first responder and which views were hidden.
- **Reports.** Each run wrote a JSON report to `spike0c/reports/`. Sign-in
  tokens were read from a scratch file; reports strip URL fragments, and no
  report contains a token.
- **The same probe for every chat.** Each chat view had the same
  document-start script: the chrome CSS and the sidebar key. It also had the
  same `on_navigation` policy, which allows only `http://127.0.0.1:47313`.

| Run | What it varied |
|---|---|
| r1 `fresh-none` | First start, default store. B opened before sign-in; A opened at `/<env>/<thread>#token=<one-time pairing token>`. Static capability `local`, `webviews:["main"]`. |
| r2 `restart-windows` | Restart, no token. Added at runtime: a capability naming T3's origin and scoped to `windows:["main"]`. |
| r3 `restart-webviews` | Restart. Added at runtime: the same capability scoped to `webviews:["t3-chat-a"]`. Details panel hidden from here on. |
| r4 `restart-ticketry-shape` | Restart. Static capability shaped exactly like Ticketry's `studio-main.json`: `local:true`, `windows:["main"]`, no remote. |
| r5 / r6 `named-store-*` | A named persistent store (`data_store_identifier`, macOS 14+). First start with a fresh token, then a restart. This stands in for step 15's "fresh profile". |
| r7 `restart-hidden-nav` | B hidden, then navigated. Sampled every 500 ms for 5 s. |
| r8 `restart-route-escape` | Synthetic ⌘N and `history.pushState` in A. |
| r9 `keys-nofilter` / `keys-filter` | ⌘N and ⌘K, without and with a capture-phase key filter in the init script. |

### 11. Sign-in and storage — passed, with a change to the plan

- **Without a cookie,** T3 redirects any thread route to `/pair`
  (r1 `b_beforeSignIn`, r5). The thread in the URL is lost.
- **The pairing token works in place.** Opening `/<env>/<thread>#token=…`
  exchanges the token there and lands on the thread, with its composer
  visible. The fragment is gone from `location.href` afterwards (r1
  `a_afterSignIn`, r5).
  - The plan's "land on the site root, then navigate" step is not needed.
- **One sign-in covers every chat view.** After A signed in, reloading B
  showed its thread: the chat views share one cookie store (r1
  `b_afterReload`).
- **The cookie survives a restart** in both the default store (r2, r3, r4,
  r7–r9 needed no token) and a named store (r6).
- **A named store starts empty.** It showed `/pair` even though the default
  store was signed in (r5). Ticketry can therefore keep T3's session out of
  its own page's store, on macOS 14 and later.
- **Older macOS: not tested.**

### 12. IPC — passed for Ticketry's shape; one shape is dangerous

- **Tauri injects `window.__TAURI_INTERNALS__` into T3's page** (`object` in
  every chat probe). The page can try `invoke`; only the ACL stands in the
  way.
- **Ticketry's own capability shape refuses the chat** (r4):
  `local:true`, `windows:["main"]`, no `remote`.
  - The local main page got `SECRET-REACHED`.
  - Both chat views were refused: "spike_secret not allowed on window
    "main", webview "t3-chat-a", URL: http://127.0.0.1:47313/ … allowed on:
    [windows: "main", URL: local]".
  - r1 (`webviews:["main"]`) gives the same result.
- **A window-scoped capability that names T3's origin hands T3 every
  permission it lists** (r2). Both chat views reached the command.
  - Rule for Phase 1: never add a `remote` entry to a window-scoped
    capability. Scope capabilities to web view labels.
- **A web-view-scoped remote capability reaches only that view** (r3). Chat A
  was allowed; B was refused.
- **The result carries over to Ticketry.** The spike uses the same ACL mode
  as Ticketry: `build.rs` calls `tauri_build::try_build` with an explicit
  `AppManifest::new().commands(...)` list (Ticketry:
  `studio/src-tauri/build.rs:15-55`).

### 13. Chrome — passed, with one more panel to hide

- **The planned chrome is hidden.** The localStorage key and the planned CSS
  hide the header, the left sidebar, its gap and its control. The chat column
  fills the view (`visible:1100x720`). `sidebarPref` reads back `"false"`.
- **The planned list missed one panel.** T3 also shows a thread details card
  at the top right, `aside[data-thread-details-panel="inline"]`. It holds the
  machine name, "Open in …", "Add project script", the branch, "Publish
  repository" and uncommitted changes.
  - Ticketry owns the worktree, so this panel is hidden from r3 on.
- **Selector files, tagged with the release:**
  `chrome/t3-chat-chrome.t3-0.1.14.css` and
  `chrome/t3-chat-init.t3-0.1.14.js`.
- **Leaving the thread.** The ways to leave are listed in
  `source-reports/read_web-chrome.md` ("Every way to leave the current
  thread"). The runtime results:
  - **`on_navigation` does not see in-app route changes.** In r8,
    `history.pushState('/')` moved A to `/draft/<id>`, and `on_navigation`
    recorded nothing (`inAppRouteChangesSeenByOnNavigation: 0`). It only
    stops real navigations: `location.href = 'https://example.com/…'` was
    refused and the page stayed put, and `window.open` returned `null`
    without opening a window.
  - **Ticketry must guard the route itself, continuously.** Checking only on
    show or focus misses drift while a chat stays visible and focused: a
    thread link in a message, the related-thread control, or an archive
    bouncing the page to `/`. The page cannot report this, because its IPC
    is refused. Two options for Phase 1:
    - poll `location.pathname` with `eval_with_callback` while the chat is
      visible, and navigate back on drift;
    - lock the route inside the page: at document start, record the thread
      path, then wrap `pushState`/`replaceState` and handle `popstate` to
      snap back.

    Neither option was tested.
  - **The key filter works.** A capture-phase `keydown` filter in the init
    script swallows the chords before T3's listeners. Without it, ⌘N opened
    the "new thread in" palette. With it, ⌘N and ⌘K were blocked and no
    dialog opened (r9). Only ⌘N and ⌘K were exercised. The spike matched
    `e.key` with Cmd or Ctrl. The committed init file narrows this to Cmd
    and `e.code`: Ctrl+N/P/B/K/O are macOS text-editing keys, and Option
    changes `e.key`.
  - **Cmd+number thread jumps** stay inactive while `window.desktopBridge`
    is undefined (`desktopBridge: "undefined"` in every probe).

### 14. Two chats — passed for chat views; Ghostty and overlays open

- **Fast switching.** 40 hide/show/`set_focus` cycles ran at 40 ms (1.7 s in
  total), ending on A and then on B. Each time the visible view was the only
  one not hidden, and AppKit's first responder was that view's `WryWebView`.
  `document.hasFocus()` was true only there, and the hidden chat reported
  `visibilityState: "hidden"`.
- **Focus back to Ticketry.** `set_focus` on the main web view moved the
  first responder to `main` while chat B stayed visible above it.
- **A late navigation stays hidden.** B was hidden, then navigated
  (r7 `hiddenNav_*`):
  - B stayed `hidden` throughout, sampled every 500 ms for 5 s;
  - A kept the first responder;
  - B's page loaded with `visibilityState: "hidden"`.
- **Retargeting a view to another thread works.** `Webview::navigate` loaded
  the new thread (r1 `lateNav_b`).
- **Closing a chat view** left the window and the other chat working
  (r1 `afterCloseA_*`).
- **Stacking.** Subview order is `main`, then the chat views in creation
  order. Chat views sit above `main`, so a Ticketry overlay drawn in `main`
  cannot cover a visible chat. Phase 1 must hide the chat while an overlay is
  open.
- **Restart.** Every restart run reopened both chats signed in.
- **Not covered here:**
  - switching to a Ghostty terminal tab (Ghostty's native view was not in the
    spike);
  - a real Ticketry overlay;
  - typing from a real keyboard (the first responder and `hasFocus` were
    checked instead).

  These move to Phase 1's exit tests.

### 15. Browser fallback — partly covered

- **Standing in for a fresh browser profile:** the named store in r5
  started empty and followed `/<env>/<thread>#token=…` straight to the
  thread.
- **Not tested:** a real browser (Safari or Chrome). Playwright and its
  browsers are not installed here, and the disk left was too small to add
  them. The code path is the same web client, but this stays a Phase 1 check.

### G3 verdict

**Changed, on macOS 27.2.1 only.** It works for chat web views: sign-in, the shared cookie,
restart, IPC refusal in Ticketry's capability shape, chrome, two-chat
switching, focus, and late navigation.

It is marked Changed rather than Passed because two findings change Phase 1's
design:

- **The route guard.** `on_navigation` cannot see in-app route changes, so
  Ticketry must guard the route itself.
- **Overlays.** Chat views draw above `main`, so an overlay cannot cover a
  chat; the visible chat must be hidden while an overlay is open.

By the user's decision, G3 is marked on macOS 27 only; older versions are
untested. **Deferred, not decided by the user:** three parts G3 names move to
Phase 1's exit, to be tested inside Ticketry:

- the Ghostty tab;
- Ticketry overlays;
- the `WebviewWindow` command breakage, which was confirmed by source reading
  only, since the spike has no Ticketry commands.

### Files

- `spike0c/`: `Cargo.toml`, `build.rs`, `tauri.conf.json`,
  `capabilities/main-local.json` (r4's shape; r1–r3 used
  `webviews:["main"]`), `dist/index.html`, `src/main.rs`.
  - Build it with Ticketry's `studio/src-tauri/Cargo.lock` copied next to
    `Cargo.toml`. A fresh resolve pulls a `tauri-runtime` that does not
    compile with tauri 2.11.5.
  - `src/main.rs` is the final version. It includes r7–r9's steps; the
    `SPIKE_STORE` and `SPIKE_KEYFILTER` switches select the store and the
    key filter.
- `spike0c/reports/r*.json`: one report per run.
- `spike0c/screenshots/`: chat A after sign-in in a fresh named store, and
  chat B after the switching loop, both with the chrome CSS applied.
  - Screenshot coordinates: a macOS 27 window draws its content under the
    title bar, so most of the 40 px strip sits beneath it. Chat views share
    the main web view's coordinates, so Phase 1 should take the chat's
    bounds from the tab body's DOM rectangle.
- `chrome/`: the selector files above.
- **Cleanup.** The spike wrote these, which are removed after the run:
  `~/Library/WebKit/spike0c`, `~/Library/HTTPStorages/spike0c.binarycookies`
  and `~/Library/Caches/spike0c`.
