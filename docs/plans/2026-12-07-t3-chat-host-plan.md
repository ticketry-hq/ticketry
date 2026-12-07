# T3 chat host for Ticketry — plan

Status: revision 2, 2026-12-07, with Phase 0A, 0B and 0C results added the
same day (0C on macOS 27 only, in a standalone Tauri spike). Phases 1 to 4
are not yet revised. No feature code exists.
Branch: `feature/t3-chat-host-phase0`, created from local `main` at
`63eaedad` (the plan was first written against `09775ab5`).
Phase 0 evidence: [`2026-12-07-t3-chat-host-phase0/`](2026-12-07-t3-chat-host-phase0/README.md).

Revision 2 replaces the first draft. It folds in every amendment from the
[plan review](2026-12-07-t3-chat-host-plan-review.md) and re-reads T3 Code at
the commit the pinned release was built from. Section 12 lists what changed.

This is a phased plan, not an LLD. Each build phase gets its own `LLD.html`
(repository `lld-html-authoring` skill) after Phase 0 has replaced the
assumptions below with facts.

## 1. Goal

Ticketry stays the product the user opens. It keeps deciding what gets worked
on, when, with which prompt, and in which folder. For a run that chooses it, a
T3 Code server hosts the agent instead of a tmux terminal, and T3's own chat
page is shown inside the ticket's tab. The same chat is reachable from T3's
phone app.

### Decisions

| # | Decision | Source |
|---|---|---|
| D1 | Ticketry is the middle layer. T3 Code runs as a pinned server beside it. T3 is not forked and nothing is deleted from it. | User, 2026-12-07 |
| D2 | The host is a per-run choice with a default: `terminal` (tmux, today) or `t3_thread`. Never both on one run. | User |
| D3 | The chat UI is T3's own web page in a second web view inside the tab. Ticketry does not re-implement T3's chat rendering and does not import T3's components. | User |
| D4 | T3's sidebar and header are hidden by styles injected into that web view. No patch to T3's web client. | User |
| D5 | Ticketry shows nothing of its own inside the chat. | User |
| D6 | No backward compatibility for now. Existing Ticketry data and schemas need not be preserved. | User |
| D7 | The T3 server is a separate sidecar that Ticketry starts, with its own data home. The user's everyday T3 server is not used and is no longer tested in Phase 0. | Review; the user has not objected. Reopen with Q2. |

### Vocabulary

- **Provider** keeps its meaning: Claude, Codex, and the others in the
  provider enum.
- **Host** is where a run executes: `terminal` or `t3_thread`. A run on the
  `t3_thread` host still has a provider and a model. The user-facing name for
  the `t3_thread` host is "Chat".
- **Sidecar** is the T3 server process Ticketry starts and supervises.
- **Thread** is T3's unit: one chat with one agent session. A thread can have
  many **T3 runs**, one per turn. A **Ticketry run** is one `agent_run` row and
  covers the whole time Ticketry treats that thread as its agent.

### Non-goals

- Tickets, workflow state or stage information on the phone. T3's clients show
  threads by project. The ticket key goes in the thread title and that is all.
- Removing the terminal host.
- Visibility work inside Ticketry (inbox, timeline, reasons on rows). It is
  independent of this plan; see section 11.
- Stage pipelines, merge preparation and parallel subtree runs on the Chat
  host. They stay on the terminal host until Phase 3 is stable.

## 2. Shape

```
Ticketry desktop (Tauri)
 ├─ main web view ......... Ticketry UI: tickets, tabs, launch, status badges
 ├─ chat web view ......... T3's chat page for the selected thread, chrome hidden
 │                          (child web view placed over the Chat tab body)
 └─ Rust services
     ├─ workflow, launch policy, run records ........ unchanged owners
     ├─ host seam: terminal | t3_thread ............. new
     └─ T3 host service
         ├─ supervises the sidecar process
         ├─ launches and stops threads (T3 protocol over WebSocket)
         ├─ registers projects, mints sign-in links and tokens (t3 CLI)
         └─ reads thread snapshots (HTTP) and reports lifecycle and run end

T3 server (sidecar: pinned release, own data home, loopback only)
 ├─ owns: agent session, transcript, approvals, queueing, recovery
 ├─ serves: its web client (what the chat web view loads)
 └─ agents reach Ticketry's MCP server with a per-run credential (Gate G1)

T3 phone app / T3 web ──(Tailscale or T3 Connect, Phase 4)──▶ same sidecar
```

## 3. The three gates

The review moved three questions to the front because their answers change
the design of later phases. Each is a gate: the named phase does not start
until its gate is passed in Phase 0.

| Gate | Question | Blocks | Status after Phase 0 |
|---|---|---|---|
| G1 | Can Ticketry authenticate an individual run? A thread id is visible in the chat URL and on every paired device, so it can locate a run but must not be the credential. | Phase 3 (ticket automation). Phase 2 can ship Conversations without Ticketry MCP if G1 is still open. | **Changed.** Candidate A fails; A′ and A″ deliver an isolated per-run credential on both providers. Ticketry-side revocation, cross-run refusal and the global `ticketry` exposure are still to test. Section 5, "Phase 0 results". |
| G2 | Can Ticketry recover a launch whose reply was lost? After a crash between T3 accepting the prompt and Ticketry recording the thread, recovery must leave one Ticketry run, one thread and one first prompt. | Phase 2 | **Passed** at protocol level, on the condition that Ticketry persists `threadId` and `commandId` before sending. |
| G3 | Does the tab reliably show the selected thread on every supported Mac? That covers two chats, fast switching, overlays, focus, restart, and macOS 11 through current. | Phase 1 | **Changed, on macOS 27.2.1 only** (the user's decision, 2026-12-07; older versions untested). Proven in a standalone Tauri 2.11.5 spike: sign-in, shared cookie, restart, IPC refusal, chrome, two-chat switching, focus, late navigation. Changed because Ticketry must guard the chat's route itself and hide the chat under overlays. **Deferred to Phase 1's exit (not a user decision):** the Ghostty tab, real Ticketry overlays and the `WebviewWindow` command breakage. Section 5, "Phase 0 results (0C)". |

## 4. Evidence

Two codebases were read. Ticketry is `main` at `09775ab5`. T3 Code is the
release commit unless a row says otherwise.

### The pinned release

| Fact | Where |
|---|---|
| npm's provenance ties `t3@0.1.14` to commit `d0773a65` (2026-12-05). The first draft cited `b6272f53`, which is 326 commits later and is not what the release runs. **Phase 0:** the binary was most likely built from `c0eed732`, the commit tagged `v0.1.14`, 48 commits earlier; provenance records the workflow's own head. Every T3 line cited here is identical at both commits. | npm attestation for `t3@0.1.14`; Phase 0 `source-reports/read_recheck-release-table.md` §0 |
| The npm package is a 7-file wrapper. On first use it downloads a self-contained executable, `t3-0.1.14-darwin-arm64.tar.gz`, from the GitHub release, checks it against the release's `SHA256SUMS`, and unpacks it into `<T3CODE_HOME>/runtime/versions/0.1.14`. Node is needed only to run the wrapper. | `t3@0.1.14` `bin/t3.mjs` |
| Published checksum for the macOS archive: `3c81a83ff430ab595097d573b78adeb4b2106b981bba0ea1f8d138af7c7260ab`. | Release `v0.1.14` `SHA256SUMS` |
| macOS builds exist for arm64 only. Ticketry releases are arm64 only as well. | `bin/t3.mjs` `SUPPORTED`; Ticketry `studio/release/manifest.v1.json:99` |
| Database migration level 130 (confirmed in the binary; `d0773a65` itself is at 131). Orchestration protocol version 2; HTTP clients must send `x-t3-orchestration-protocol: 2`. The WebSocket takes query parameter `orchestrationProtocol=2` instead, and refuses the upgrade with 426 without it. | wrapper `package.json`; T3 `packages/contracts/src/environment.ts:14-17`, `environmentHttp.ts:109`, `apps/server/src/ws.ts:899-904` |
| A foreground server does not update itself. | T3 `docs/internals/07_server-updates.md:8` |

### T3 at the release commit (`d0773a65`)

| Fact | Where |
|---|---|
| Every page forbids framing, so an iframe cannot work. | `apps/server/src/http.ts:717-718` |
| No embed or single-thread mode. `/threads/<environmentId>/<threadId>` only redirects to the normal thread route `/<environmentId>/<threadId>`. | `apps/web/src/routes/threads.$environmentId.$threadId.tsx` |
| Sidebar markers `data-slot="sidebar"` and `sidebar-wrapper`; its open state is stored under localStorage key `chat_thread_sidebar_open` as JSON `false`/`true`, read once at load. **Corrected in Phase 0:** the chat header has a stable marker, `<header data-chat-header>`, which T3's own code queries. | `apps/web/src/components/ui/sidebar.tsx:253-260,400-409`, `AppSidebarLayout.tsx:480`, `ChatView.tsx:3810-3812` |
| A successful pairing on `/pair` redirects to the site root, not to a thread. **Phase 0 source reading:** a `#token=` on any other path is exchanged in place, so a link to `/<env>/<thread>#token=…` may land on the thread. **Confirmed at runtime in 0C:** it lands on the thread and the fragment is removed. Without a cookie, any thread route redirects to `/pair` and loses the thread. | `apps/web/src/routes/pair.tsx:48-53`, `apps/web/src/environments/primary/auth.ts:360-407` |
| The CLI has `thread list`, `start`, `send` and `show`. It has no stop. `thread start` returns the thread id only after the prompt is submitted. | `apps/server/src/cli/thread.ts:966-1199` |
| The CLI starts threads through T3's own MCP endpoint (`/mcp`) using a session it mints from the server's secret store. | `apps/server/src/cli/thread.ts:262-290` |
| The launch request accepts a caller-chosen `commandId`, an optional caller-chosen `threadId`, `reuseExistingThread`, and an optional `initialMessage` with its own `messageId`. It has no per-thread environment or MCP field. | `packages/contracts/src/orchestrationV2.ts:4369` |
| Launch and command dispatch are WebSocket RPCs. The HTTP surface for threads is read-only snapshots. | `packages/contracts/src/rpc.ts:2291,2427`, `environmentHttp.ts:777-810` |
| Workspace choices are `root`, `existing_worktree` and `worktree`. **Corrected in Phase 0:** `root` is replaced by a managed folder only in T3's Scratch project, and `defaultThreadEnvMode` applies only on T3's MCP path; the WebSocket launch requires `workspaceStrategy`. | `orchestrationV2.ts` (strategy union), `apps/server/src/orchestration-v2/ThreadLaunchService.ts:1563-1576`, `apps/server/src/mcp/toolkits/project/handlers.ts:409-413` |
| Commands include `thread.stop`, `thread.archive`, `thread.delete`, `run.interrupt`, `message.dispatch` and `runtime-request.respond`. | `orchestrationV2.ts` command union |
| T3 run statuses: preparing, queued, starting, running, waiting, completed, interrupted, failed, cancelled, rolled_back. | `orchestrationV2.ts:792` |
| MCP servers are defined for the whole environment or per project, not per thread. **Phase 0:** a thread can switch servers on or off (`toolOverrides` on `thread.create`, or `thread.tool-overrides.set` while idle), and a thread's `true` turns on a server that settings hold disabled. | `packages/contracts/src/settings.ts:1304,1695`, `agentTools.ts:147-156`, `orchestrationV2.ts:3466,3588-3594` |
| **Corrected in Phase 0:** the Claude adapter does set `T3CODE_THREAD_ID`, and Claude's MCP children received it. Under Codex, servers from the user's `~/.codex/config.toml` get it per thread, but servers defined in T3's settings get only their configured env. | `ClaudeAdapterV2.ts:1888`, `CodexAdapterV2.ts:1798-1854`; Phase 0 step 7 |
| Sign-in links and bearer tokens can be minted from the CLI with no human present: `t3 auth pairing create`, `t3 auth session issue`. Projects: `t3 project add`. | `apps/server/src/cli/auth.ts:103,293`, `cli/project.ts:409` |

Read at `b6272f53` only and to be re-checked at the release in Phase 0: the
environment variable names in section 5, the separate ownership lock under
`T3CODE_HOME`, the cookie's attributes, that the managed policy file is
system-wide, and that `t3 service install` writes a LaunchAgent. **All
re-checked in Phase 0 step 3**, with three changes that matter: the cookie
name contains the port, macOS has a second managed-policy source (a
configuration profile), and the LaunchAgent label is fixed per user whatever
the home.

### Ticketry (`main` at `09775ab5`)

| Fact | Where |
|---|---|
| Tauri is pinned at `=2.11.5` with no features. `Window::add_child` and `WebviewBuilder` need crate feature `unstable`. | `studio/src-tauri/Cargo.toml:137`; docs.rs `tauri/2.11.5` |
| The only capability names the window `main` and is local-only. | `studio/src-tauri/capabilities/studio-main.json` |
| Minimum macOS is 11.0. | `studio/src-tauri/tauri.conf.json:57` |
| Workspace tab kinds are a closed set in TypeScript and Rust. `changes` is presentation-only and stripped before saving. Terminal tabs are derived from terminal-session rows. | `studio/src/features/workspace-tabs/types.ts:1-5`, `…/work_management/workspace_tab_order.rs:51-83`, `studio/src/features/agents/terminal/hooks.ts:37-90` |
| Every launch path reaches `TerminalLaunchRuntime::materialize_and_create`. The only production implementation is tmux. `terminal_session.tmux_session_name` is non-null. | `…/ticketry-terminal/src/terminal/launch/runtime.rs:29`, `…/entities/terminals/session.rs:7-10` |
| Replacement finds a work item's previous agents through terminal-session rows and ends them with the tmux cleanup service. A run with no session row is invisible to it. | `…/ticketry-agent-execution/src/execution/replacement.rs:49-77` |
| A serial graph run starts the next item only when the previous one is satisfied and has no live work. Retry checks `agent_run.ended_at` and the session rows. | `…/graph_run_service/claim.rs:215,232-239` |
| Lifecycle facts enter through `LifecycleService::apply_lifecycle_fact`. **Corrected in Phase 0:** production records a run's end through the transaction variants `apply_terminal_fact_in_observed` (tmux reconciliation and cleanup journal) and `apply_terminal_fact_in` (launch outcome, not tied to tmux); `apply_terminal_fact` and `_attributed` are called only from tests. | `…/ticketry-runs/src/persistence/lifecycle.rs:36,235,254`, `…/ticketry-runs/src/persistence/launch_outcome.rs:191,233` |
| The MCP handshake for a run requires the run id and a bearer credential. Run mode never falls back to global. | `…/ticketry-mcp/src/connection_handshake.rs:4-12,113-121` |
| Launching a Conversation attaches and focuses a terminal. Selecting a Conversation row does the same. Scratch Conversations bypass ticket tab-order saving. The active Conversation query leaves out ended runs. | `studio/src/features/agents/terminal/instantConversationLaunch.ts:13-32`, `studio/src/app/shell/ticket-workspace/tasks/internal/instantRunTicketNavigation.ts:39-55`, `…/terminal/instant_run_ticket/query.rs:30` |
| Supervised-child precedents: the resident Codex app-server and the planner listener. | `…/ticketry-codex-app-server/src/client.rs:16-19,292-302`, `desktop/planner_runtime.rs:12-69` |
| Test gates: per-feature browser suites, the numbered overhaul matrix (`bun run --cwd studio test:overhaul`), and the desktop harness that drives the real WKWebView (`bun run --cwd studio test:e2e:desktop`). Case 124 already covers hide-and-reveal ordering for a native view under an overlay. | `studio/docs/overhaul-acceptance.md`, `studio/e2e-desktop/README.md` |

### From the review, not re-verified here

| Claim | Review's source | Checked in |
|---|---|---|
| A capability scoped to a window also covers every other web view in that window, so the chat web view would inherit Ticketry's IPC unless the capability is narrowed. | `tauri-utils 2.9.3` `acl/capability.rs` | Confirmed in source (`capability.rs:150-174`). Separately, Tauri refuses IPC from a remote origin unless a capability names it, so T3's page is refused either way. **0C runtime:** Ticketry's shape (`local:true`, `windows:["main"]`, no `remote`) refuses both chat views. A window-scoped capability that *names* T3's origin grants every chat view in the window; a web-view-scoped one grants only that view. Tauri injects `__TAURI_INTERNALS__` into T3's page either way. |
| On macOS, `data_directory` does not give a web view its own persistent cookie store. Named persistent stores need macOS 14. | `wry 0.55.1` `wkwebview/mod.rs` | Confirmed in source (`data_directory` is unused on macOS). In development the main page and T3 differ only by port and share the default store. **0C runtime:** chat views share one store, so one sign-in covers every chat, and the cookie survives a restart. A named store (`data_store_identifier`) starts empty and also persists. |

## 5. Phase 0 — prove it by hand

No Ticketry feature code. A scratch folder holds the T3 home and a throwaway
git repository. This phase needs the user's go-ahead: it downloads the T3
release and runs real agent turns on the user's Claude and Codex logins.

Standing rule for the whole phase: **every** `t3` invocation, server and CLI
alike, sets `T3CODE_HOME` to the scratch home. A CLI call without it talks to
the user's real T3.

### 0A — the release and its control surface

1. Download `t3-0.1.14-darwin-arm64.tar.gz` directly from the release, verify
   it against the checksum in section 4, and unpack it. The npm wrapper is not
   used. Record together: version, commit, checksum, protocol version,
   migration level.
2. Start the server in the foreground with `T3CODE_HOME`, `T3CODE_MODE=web`,
   `T3CODE_HOST=127.0.0.1`, `T3CODE_LAN=false`, a free `T3CODE_PORT`,
   `T3CODE_NO_BROWSER=true`, `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD=false`
   and `T3CODE_TELEMETRY_ENABLED=false`. The root command appears to start
   the server (`apps/server/src/binCli.ts:73`); confirm. Confirm nothing is
   written to `~/.t3` and no LaunchAgent appears.
3. Re-check at this release the facts section 4 lists as read at the later
   commit only.
4. **Launch by protocol (G2).** Using a throwaway script, mint a bearer token,
   open the WebSocket with protocol version 2, and call `launchThread` with a
   thread id, command id and message id chosen in advance. Then:
   - send the identical request again and confirm no second thread and no
     second prompt;
   - kill the client after sending and before reading the reply, then confirm
     the thread can be found by its pre-chosen id and adopted;
   - dispatch `thread.stop` and confirm the snapshot shows it;
   - record the wire frames for these calls, which are what the Rust client
     in Phase 2 must reproduce.
5. **Status by snapshot.** Poll `GET /api/orchestration/threads/:threadId`
   with the protocol header while a turn runs, waits on an approval, waits on
   a question, completes, is interrupted, and fails. Record the status values,
   the pending-request fields, the T3 run id and the snapshot sequence. Then
   run two short turns inside one polling interval and confirm both are
   visible afterwards. Stop the server during a pending approval, restart it,
   and record what the snapshot says.
6. Kill the server mid-turn, restart it, reopen the thread, continue the chat.

### 0B — identity and folder

7. **What the agent can see.** Add one environment-wide stdio MCP server to
   the scratch home that only reports the fields needed to establish identity
   (thread id variable present or absent, working directory, parent process).
   It must not log the rest of its environment. Start a Claude thread and a
   Codex thread. Also list which MCP servers each agent sees: agents run on
   the user's own `~/.claude` and `~/.codex`, where a packaged Ticketry may
   have registered the global `ticketry` server. If a T3-hosted agent sees
   that server, it has global authority by default, and the plan must name
   which `ticketry` entry wins.
8. **Per-run credential (G1).** Test the candidates in this order and stop at
   the first that passes:
   - **A. Project-scoped entry.** One T3 project per launch folder, with a
     project-level MCP entry whose environment carries that run's credential,
     rewritten before each launch. Fits tickets with their own worktree,
     where one live agent per work item already holds.
   - **B. Credential handed to the agent.** The environment-wide bridge
     locates the run by thread id and the agent presents a credential given
     to it at launch. This puts the credential in the transcript, which is
     readable from every paired device, so it passes only if nothing better
     exists and the user accepts that.
   - If neither passes, G1 fails with stock T3. The choices then are a small
     T3 change (against D1) or no ticket automation on the Chat host.

   The pass test, for each provider: two threads running at once in one
   project each act on their own run, each is refused when it claims the
   other's run, and each loses ordinary write authority when its run ends.
   The credential must be in place before the first prompt can call a tool.
   `terminate_current_run` stays idempotent.
9. **The agent's real folder.** Have the probe report its canonical working
   directory for three cases: a plain project folder, a project configured to
   create worktrees, and an existing Ticketry-indexed worktree. Launch with an
   explicit workspace every time. The path is enabled only if the reported
   folder equals the launch decision exactly.

### 0C — the desktop tab, with two chats

10. On the branch, enable Tauri's `unstable` feature in a throwaway commit and
    add a child web view in a development desktop build
    (`bun run desktop:dev`).
11. **Sign-in and storage.** Open a sign-in link, land on the site root, then
    navigate to the thread. Restart the app and see whether the cookie
    survived in the default store. Repeat on the oldest macOS available. The
    design in section 6 never depends on the cookie surviving.
12. **IPC.** From the chat web view's console, call a Ticketry command and
    confirm it is refused. If it is not, scope the capability to the main web
    view and repeat.
13. **Chrome.** Work out the stored value that collapses the sidebar and the
    selectors that hide sidebar, gap and header. Note what still lets the
    user leave the thread (command palette, shortcuts, links). Output: a
    selector file tagged with the release.
14. **Two chats (G3).** Open chats A and B. Switch rapidly between A, B and a
    Ghostty terminal tab. Open a Ticketry overlay and close it. Restart.
    Record for each step: which surface receives the keyboard, which thread
    is visible throughout the switch, and where focus lands when the overlay
    closes. A navigation that finishes late for a chat no longer selected
    must never become visible.
15. **Browser fallback.** In a fresh browser profile, open a sign-in link and
    confirm it can be followed by the intended thread, not just the root.

### Exit

Every gate is marked passed, failed or changed, with the evidence written
into this file. Phases 1 to 4 are revised before any LLD is written.

Stop conditions:

- Sign-in does not work in a child web view: reopen D3.
- No selector hides the header reliably and the user does not want the T3
  patch: reopen D4.
- G2 fails: the Chat host cannot be made safe to launch automatically.
- G1 fails: Phases 1 and 2 can still proceed for Conversations; Phase 3 does
  not.

### Phase 0 results (0A and 0B, 2026-12-07)

Full evidence, wire frames and snapshots:
[`2026-12-07-t3-chat-host-phase0/`](2026-12-07-t3-chat-host-phase0/README.md).
Run on macOS 27.2.1 from a scratch `T3CODE_HOME`; nothing was written to
`~/.t3`, `~/.claude`, `~/.codex` or `~/Library/LaunchAgents`.

| Step | Result |
|---|---|
| 1 Release | Checksum matches. Migration 130, protocol 2. Built from `c0eed732` (tag `v0.1.14`); provenance names `d0773a65`. |
| 2 Start | Root command starts the server; prefer `t3 serve`. **Stdout prints an admin sign-in credential.** Nothing written to `~/.t3`, no LaunchAgent. |
| 3 Re-check | All confirmed. Cookie name contains the port, so keep one stable port per home. Never run `t3 service install` (fixed per-user label). Strip `VITE_DEV_SERVER_URL` when spawning. Pass `--base-dir` as well as `T3CODE_HOME` to CLI calls. |
| 4 Launch (G2) | **Passed.** An identical resend returns `resumed:true` and creates nothing. A launch whose client died before any reply is found by its pre-chosen id and adopted by an identical resend. Same thread id with a new command id is refused. `message.dispatch` deduplicates by `commandId` only: the same `messageId` under a new `commandId` started a second run. |
| 4 Stop | `thread.stop` and `run.interrupt` both only interrupt the active run; nothing on the thread records a stop, and the user can keep chatting. `thread.archive` sets `archivedAt`, and T3's web client then redirects that thread's page to `/`. `thread.delete` makes the snapshot 404. |
| 5 Status | Run statuses seen: running, completed, failed, interrupted, cancelled. A pending question or approval shows run `running` plus a pending `runtimeRequests[]` entry of kind `user_input` or `file-change`; `waiting` was not seen. Two turns inside one poll are both visible. Graceful stop during an approval cancels the run and the request (`not_resumable`); no continuation follows. |
| 6 Kill | Agents exit within about 5 s. On restart T3 cancels the run and **starts a `restart-continuation` run by itself**; the chat continues. |
| 7 Visibility | Environment servers reach both providers. Claude children get `T3CODE_THREAD_ID`; Codex children of T3-defined servers do not. **T3-hosted agents load the user's own provider config**: the global `ticketry` and `ticketry-pocock` servers, plugins and claude.ai connectors. A project-level `ticketry` entry replaces the global one for that project. |
| 8 Credential (G1) | **Changed.** A fails (after a restart, old threads receive the newer run's credential). A′ (one T3 project per run) and A″ (one disabled per-run server switched on per thread) both deliver an isolated credential on Claude and Codex. T3 cannot revoke a live session's tools, so Ticketry must revoke on its side. |
| 9 Folder | `existing_worktree` puts the agent exactly in the worktree; `root` in the project root. Managed `worktree` picks its own folder and branch and must not be used. Use `thread.worktreePath`, not Codex's session cwd. |

**Exit status.** G2 passed. G1 changed: proceed with A″ as the working
choice (A′ as fallback), and add the Ticketry-side tests below to Phase 3's
gate. G3 is settled by 0C (next section). Phases 1 to 4 are revised next,
before any LLD.

Still to settle for G1, all needing Ticketry:

- A run's credential is refused when it claims another run's id.
- Ticketry revokes the credential when the run ends, and a resumed thread of
  an ended run (for example from the phone) can no longer write.
- `terminate_current_run` stays idempotent.
- **Global authority.** A T3-hosted agent can see the user's global
  `ticketry` server, which has cross-project authority with no credential.
  Options: Ticketry's global mode refuses callers that carry
  `T3CODE_THREAD_ID` (Claude children carry it; Codex children of a user
  config server carry it); or the sidecar runs its agents with their own
  provider homes (`homePath`), which needs separate logins. Decide before
  Phase 3.

Facts the later phases must absorb when they are revised:

- **Run end is Ticketry's record, not T3's.** Stop leaves no mark; archive
  bounces the tab; T3 may add runs by itself after a restart.
- **"Needs you" comes from pending `runtimeRequests`**, not run status
  (section 7.4).
- **Persist `threadId` and `commandId` before every send** and reuse them on
  retry, for launch and for `message.dispatch`.
- **Stopping the sidecar loses in-flight turns** and pending approvals (Q3).
- **Section 6:** with a second web view in `main`, every Ticketry command
  that takes `tauri::WebviewWindow` fails ("current webview is not a
  WebviewWindow"), and `unstable` changes how the main web view is composed
  even with no child. Commands move to `tauri::Webview` and gate on the web
  view label. The capability becomes `"webviews": ["main"]`. Remote-origin
  pages are refused by Tauri's ACL in any case, provided an `on_navigation`
  policy keeps the chat view on T3's origin
  (`2026-12-07-t3-chat-host-phase0/source-reports/read_ticketry-desktop-harness.md`).
- **Section 7.3:** `handoff.rs` moved to
  `execution/live_session_prompt_delivery/mod.rs`; the session table is
  `agent_terminal_sessions`; there are more `with_tmux` sites than listed
  (`graph_run_service/pipeline.rs:63,98`, `desktop/commands.rs:64`,
  `desktop/rust_runtime_launch.rs:124`, `graphql-schema/query_root.rs:357`,
  `temporary_profile/journal.rs:149`, dev adapter `recovery.rs:38`). Handoff
  continues a live run only when `agent_run.cwd` matches, so the Chat host
  must record `cwd`
  (`2026-12-07-t3-chat-host-phase0/source-reports/read_ticketry-citations.md`).

### Phase 0 results (0C, 2026-12-07)

**How it ran.** 0C ran on macOS 27.2.1 in a standalone Tauri app, not in
`bun run desktop:dev`. A cold install and a full debug build would not fit in
the disk left (about 10 GiB).

- The app pins Ticketry's own versions: Ticketry's `Cargo.lock`, so tauri
  2.11.5, wry 0.55.1 and tauri-utils 2.9.3. It turns on `unstable`.
- Its main window holds a local tab-strip page and two `add_child` chat
  views, each on a real T3 thread.
- A background driver produced ten JSON reports. It read the page through
  `eval_with_callback` and AppKit's first responder through `with_webview`.
- Evidence, reports and selector files:
  [`2026-12-07-t3-chat-host-phase0/`](2026-12-07-t3-chat-host-phase0/README.md),
  section "0C".

| Step | Result |
|---|---|
| 11 Sign-in | **Passed, simpler than planned.** `/<env>/<thread>#token=<pairing token>` lands directly on the thread; the token is exchanged in place and the fragment is removed. Without a cookie, any thread route redirects to `/pair` and loses the thread. One sign-in covers every chat view (shared store). The cookie survives a restart in the default store and in a named store. A named store (`data_store_identifier`, macOS 14+) starts empty. |
| 12 IPC | **Passed for Ticketry's shape.** `local:true`, `windows:["main"]`, no `remote` refuses both chat views and allows the local page. **A window-scoped capability that names T3's origin grants every chat view in the window.** A web-view-scoped one grants only its view. Tauri injects `__TAURI_INTERNALS__` into T3's page, so the ACL is the only barrier. |
| 13 Chrome | **Passed, with one more panel.** The key and the planned selectors hide header, sidebar, gap and control. T3 also shows a thread details card (`[data-thread-details-panel]`: machine name, branch, "Publish repository", changes), now hidden too. **`on_navigation` does not see in-app route changes**: `history.pushState` moved a chat to `/draft/<id>` and the policy saw nothing. It does refuse off-origin navigations and `window.open`. A capture-phase key filter in the init script swallows ⌘N and ⌘K before T3 sees them. |
| 14 Two chats | **Passed for chat views.** Forty hide/show/focus cycles at 40 ms: the visible chat was always the only unhidden view and held AppKit's first responder. Focus moves back to the main web view on request. A chat navigated while hidden stayed hidden throughout and did not take focus. `navigate` retargets a view; closing one leaves the other working. Chat views stack above `main`. **Not covered:** the Ghostty tab, a real Ticketry overlay, real keyboard input. |
| 15 Browser | **Partly covered.** A fresh named store stood in for a fresh profile and followed the token link to the thread. A real browser was not tested (no Playwright here); it moves to Phase 1. |

**Exit status.**

- **G3 changed, on macOS 27.2.1 only,** by the user's decision; older macOS
  is untested. It is Changed because Phase 1 must add a route guard and hide
  chats under overlays.
- **Deferred to Phase 1's exit:** the Ghostty tab, real overlays and the
  `WebviewWindow` breakage. These are parts of G3 that I deferred; the user
  did not decide it.
- **The 0C stop conditions did not trigger.** Sign-in works in a child web
  view (D3 stands), and the header hides reliably (D4 stands).

Facts Phase 1 must absorb when it is revised:

- **Route guard.** Ticketry owns it, because `on_navigation` sees only real
  navigations.
  - It must run continuously while a chat is visible, not only on show or
    focus. Thread links, the related-thread control and archive redirects
    move a focused chat, and the page cannot report this because its IPC is
    refused.
  - Either poll `location.pathname` with `eval_with_callback` and
    `navigate` back on drift, or lock the route at document start by
    wrapping `pushState`/`replaceState` and handling `popstate`. Decide in
    the LLD, after a test.
  - Keep the key filter (Cmd only, matched on `e.code`). Keep the
    `on_navigation` origin policy.
- **Sign-in.** Navigate to `/<env>/<thread>#token=…` with a fresh one-time
  pairing token whenever a chat lands on `/pair`. There is no root-then-thread
  dance.
- **Capabilities.** Never put a `remote` entry on a window-scoped capability.
  Scope by web view label. The planned move to `"webviews": ["main"]` stays.
  Correct the earlier "refused either way": that holds only while no
  capability names T3's origin.
- **Overlays.** Chat views draw above `main`, so a Ticketry overlay cannot
  cover a chat. Hide the visible chat while an overlay is open, and restore
  focus after it closes.
- **Phase 1 exit tests.** The Ghostty tab, overlays, the `WebviewWindow`
  command breakage, real keyboard input and a real-browser sign-in move into
  them.
- **Chrome files.** Ship the selector and init files from
  `2026-12-07-t3-chat-host-phase0/chrome/`, tagged `t3-0.1.14`, and add the
  details-panel selector to section 9's review.
- **Bounds.** Take the chat's bounds from the tab body's DOM rectangle. The
  chat views share the main web view's coordinates, and on macOS 27 the
  content runs under the title bar.

## 6. Phase 1 — a chat tab on a Conversation, development only

What the user gets: in a development desktop build, a Conversation can show
T3's chat for a thread in its tab. The sidecar and the thread are still made
by hand.

### Native side (app tier, narrow host commands)

- One chat web view per window, created with `Window::add_child`, reused
  across chats by navigating. Commands: create, place, show, hide, navigate,
  close. Modelled on the native terminal placement commands.
- **It is visible only when three things are true:** it is signed in, its
  current route is the thread of the **currently selected** tab, and no
  Ticketry overlay is open. Each navigation carries a selection counter. A
  page that finishes loading for an older selection is ignored and stays
  hidden.
- Sign-in lands on the site root, so the sequence is: sign-in link, wait for
  the root, navigate to the thread, then show.
- It runs the Phase 0 injection as an initialization script, refuses
  navigation outside the sidecar's origin, and hands external links to the
  system browser.
- **IPC.** Ticketry's capability is scoped to the main web view. A test
  proves the chat web view is refused.
- **Cookies.** The default persistent store is used and treated as an
  optimisation. A missing or expired cookie leads to a silent new sign-in on
  every macOS version, so macOS 11 to 13 need no separate path. Browser
  sessions from earlier launches are revoked at start-up.

### Frontend

New folder `studio/src/features/agent-chat/`:

- `ChatTabBody`: a placeholder element whose rectangle drives the web view's
  bounds, plus the non-live states in section 9.
- An endpoint reader and a development-only run-to-thread lookup.
- A presentation-only `chat` tab kind, stripped before saving the way
  `changes` is. It touches `WorkspaceTabStrip`,
  `useWorkspaceTabPresentation`, `WorkspaceTabBody` and
  `studioWorkspaceTarget`; extract from those files instead of growing them.
- Gated like the conversation prototypes: a non-production build plus a URL
  parameter.

### Overlays, focus and keyboard

- While a Ticketry modal, popover or command palette is open, the chat web
  view is hidden with the ordering rules the native terminal already follows
  (overhaul case 124). When the overlay closes, focus returns to where it was
  before the overlay opened.
- Tab-next, tab-previous and close must work while the chat has focus. The
  mechanism comes from Phase 0C. Remote content must not gain general IPC.

### Browser development (`bun run web`)

There is no second web view and framing is forbidden, so the tab shows a link
that opens the intended thread in the browser.

### Tests and project rules, in this phase

- Feature-map entry `docs/feature-map/agent-chat.md` with an `Editions:`
  line, and its suite `studio/e2e/features/agent-chat.spec.ts`. The browser
  suite covers the tab, the placeholders and the link. Run
  `bun run --cwd studio test:e2e:feature agent-chat`; the drift check passes.
- A numbered case in `studio/docs/overhaul-acceptance.md` for chat-tab
  occlusion and selection, run through `bun run --cwd studio test:overhaul`.
- A desktop harness case of its own for the two-chat scenario
  (`bun run --cwd studio test:e2e:desktop`): native focus, stacking, and that
  the visible thread is always the selected one.
- `bun run typecheck`, `bun run --cwd studio test`,
  `bun run --cwd studio build`.

### Exit

- The chat tab shows the selected thread; composer and approvals work; chrome
  is hidden.
- Rapid switching between two chats and a terminal never shows the wrong
  thread and leaves no stray web view.
- Terminal tabs behave exactly as before.
- The section 9 review checklist has been run on the built tab.

Size: medium.

## 7. Phase 2 — Ticketry owns the sidecar, launch and recovery (Conversations)

What the user gets: starting a Conversation with host "Chat" just works.
Ticketry starts the sidecar, creates the thread, opens the chat, shows the
usual status badge, and can find the chat again after it ends.

### 7.1 Sidecar supervision

- A new crate in the `execution` tier, named for what it does (for example
  `ticketry-t3-host`), wired in the `app` tier, with public items exported
  only from `lib.rs`.
- It follows the planner and Codex app-server patterns: started once the
  data-directory guard is owned; port from an environment variable with a
  fixed default; endpoint published through `RuntimeStartupConfiguration`;
  restart with backoff; failure reported through service health.
- The sidecar home is a folder inside Ticketry's data directory.
- One file holds the pin: version, commit, archive checksum, protocol
  version, migration level. Start-up refuses anything else with a clear
  message.
- In this phase the executable's path comes from a development setting.
  Bundling is Phase 5.

### 7.2 Launch and stop by protocol

The CLI is not used to start or stop threads. It has no stop, and its start
leaves a window in which T3 holds a running thread Ticketry never recorded.

- A small Rust client for T3's WebSocket protocol, limited to three calls:
  launch a thread, dispatch a command, and read the result. Its frames are
  the ones recorded in Phase 0A. Version 2 is required exactly.
- **Order of operations.** Ticketry chooses the thread id, command id and
  first-message id and saves them with the intended launch **before**
  dispatch. This extends the existing launch claim and launch effect records.
- **Recovery.** On restart, a launch with no recorded outcome is resolved by
  asking T3 for the thread by its pre-chosen id. If it exists it is adopted.
  If it does not, the same request is sent again with the same ids.
- **Folder.** Every launch names an explicit workspace. The folder T3 reports
  must equal the launch decision or the launch is failed and stopped.
- **Stop.** Ticketry dispatches `thread.stop`, then waits for a snapshot that
  confirms it. Only a confirmed stop counts as cleanup.
- The CLI remains for registering projects and minting sign-in links and
  tokens, always with the sidecar's `T3CODE_HOME`.

Acceptance: simulate a lost reply and a restart; the result is one Ticketry
run, one thread and one first prompt.

### 7.3 Host seam and records

D6 lets the data model change freely.

- Launch decision and launch material gain `host`.
- `agent_run` records the host and, for `t3_thread`, the T3 environment id
  and thread id. Migration first, then the SeaORM entity, then Seaography
  registration. No hand edits to generated SDL or bindings.
- `terminal_session` stays tmux-only. A `t3_thread` run has no session row,
  so nothing may infer "no session row" as "no agent".
- A host-neutral seam sits above `TerminalLaunchRuntime` with four
  operations: start a run on its host, find a work item's live runs, stop a
  run and confirm it is gone, and deliver a follow-up message. Two
  implementations. The call sites that hard-wire tmux today go through it:
  `run_now/launcher.rs`, `reconciliation/service.rs`, `replacement.rs`,
  `handoff.rs`, the merge-preparation launcher and the MCP crate.

### 7.4 Status and when a run ends

A watcher polls the snapshot endpoint for each live `t3_thread` run, with a
bearer token and the protocol header. It keeps the last T3 run id and
snapshot sequence per thread, so two turns between polls are both accounted
for. It reports through `LifecycleService::apply_lifecycle_fact`.

Provisional mapping, to be corrected from Phase 0A step 5:

| T3 state | Ticketry lifecycle fact |
|---|---|
| T3 run preparing, queued or starting | `session_start`, then `turn_start` |
| T3 run running | `turn_start` or `tool_use` |
| T3 run waiting with a pending approval | `permission_required` |
| T3 run waiting with a pending question | `awaiting_input` |
| T3 run completed, interrupted or cancelled | `turn_complete` |
| T3 run failed | `error` |
| No active T3 run | `idle` |

**A finished turn does not end the Ticketry run.** The thread stays open for
another message, exactly as a terminal run stays alive while its tmux session
exists. A Ticketry run on the Chat host ends only in these cases:

| Cause | Who records the end |
|---|---|
| Ticketry stops it: the user ends it, replacement, `terminate_current_run`, or a graph run is cancelled | Ticketry, after T3 confirms `thread.stop` |
| The thread is stopped, archived or deleted from T3 (for example from the phone) | The watcher, once a snapshot confirms it |

In both cases the end is published with the existing
`apply_terminal_fact_attributed`, with an origin that names the host.

**An unreachable sidecar ends nothing.** Liveness is unknown. The run is
shown as "Chat host unreachable", serial graph runs do not advance, and the
watcher reconciles when the sidecar is back. A reconciliation pass also runs
at start-up.

**After a run ends** its MCP credential is revoked and the thread stays
readable. If someone later sends a message to that thread from the phone, T3
will run it; stock T3 gives Ticketry no way to refuse. Default behaviour, to
be confirmed as Q4: the ended run stays ended, the agent has no Ticketry
authority, and Ticketry marks the chat "Active outside Ticketry". A
Conversation can be resumed as a new run on the same thread; a ticket cannot.

The frontend's "Stalled" rule (60 seconds without terminal output, overhaul
case 85) does not apply to `t3_thread` runs.

Acceptance: a sidecar outage during a pending approval, and two turns between
polls.

### 7.5 Conversations become host-aware

- A Conversation row resolves to its host. Launch and selection open the chat
  tab for a `t3_thread` run and attach a terminal only for a `terminal` run.
  This replaces the terminal-only path in `instantConversationLaunch.ts` and
  `instantRunTicketNavigation.ts`.
- `chat` becomes a durable tab kind: the TypeScript union and the Rust
  tab-order validation, with ownership checked against `agent_run`. Scratch
  Conversations bypass ticket tab-order saving today, so their selection is
  remembered through the workspace target.
- An ended chat can be found again. The active Conversation query leaves out
  ended runs; ended `t3_thread` Conversations stay listed, marked ended, and
  open a readable transcript.
- The Conversation composer gains a host choice with the default from
  settings. Settings gains the default host.
- Sign-in is automatic and silent.

Acceptance: switch between a terminal Conversation and a chat Conversation;
restore the selection after a restart; reopen an ended transcript.

### 7.6 Project rules

- Update feature-map entries `agent-chat`, `conversations`,
  `ticket-workspace-tabs`, `agent-launch`, `agent-lifecycle-and-status`,
  `startup-and-service-health` and `settings`, and their suites. The drift
  check passes.
- New numbered overhaul cases for lost-reply recovery, host-unreachable
  status, and ended-chat reopen.
- Desktop harness: launch a Chat Conversation end to end.

### Exit

A Conversation started with the Chat host runs with no manual step, shows
correct badges through working, waiting, done and failed, survives a lost
reply and a restart, ends only by the rules in 7.4, and can be reopened after
it ends.

Size: large. The protocol client, the seam and the end-of-run rules are the
bulk. It is larger than the first draft estimated.

## 8. Phase 3 — tickets

Blocked by Gate G1.

What the user gets: a ticket stage can run on the Chat host, and the workflow
advances exactly as it does on the terminal host.

- **Run authority.** The mechanism that passed G1 is built. The handshake
  rule is unchanged: a run id plus an independent credential, delivered
  before the first prompt can call a tool, never falling back to global. If
  T3-hosted agents also see the user's global `ticketry` entry (Phase 0B step
  7), the run-scoped entry must win or the global one must be absent for
  those agents.
- **Worktrees.** A ticket's thread is bound to its existing Ticketry
  worktree with `existing_worktree`, and the reported folder is verified.
  Each launch folder is a T3 project. If candidate A passed G1, a ticket run
  on the Chat host requires its own worktree.
- **Prompts.** The stage prompt from `compose_task_prompt` is the first
  message. Follow-up handoff prompts go through the seam's deliver operation
  and become a queued message on the thread.
- **Provider and model.** Launch-binding provider, model, reasoning and
  profile map to T3's model selection, runtime mode and interaction mode.
  The sidecar's provider instances are seeded at start-up.
- **Replacement.** Replacement asks the seam for the work item's live runs on
  **both** hosts, stops each, and waits for confirmed cleanup before the new
  agent starts. Today it looks only at terminal-session rows, so without
  this change a chat run would keep going beside its replacement.
- **Serial progression.** The claim and retry checks read liveness through
  the seam, not through session rows. A sidecar outage means "unknown", which
  blocks progression until reconciled.
- **Default.** The default host is a setting; the launch picker can override
  it per run.
- **ADRs.** A new ADR records that a `t3_thread` run lets T3 drive Codex
  through its own app-server, which ADR 0012 forbids for the resident
  app-server. ADR 0013's one-live-agent rule is restated as host-independent.
- **Thread titles** start with the ticket key.

Acceptance cases:

- Replacement from terminal to chat, and from chat to terminal. The next
  agent starts only after Ticketry has confirmed the previous one is gone.
- A serial retry after a sidecar outage.
- One Story goes from Ideas through its stages to Review on the Chat host,
  including an agent-origin transition through MCP and a human-only gate.

Size: large.

## 9. Chat tab — interaction notes

### What is there today

Agent work is shown only as a raw terminal. There is no structured view of
messages, tool calls or approvals; approving means typing into the terminal;
"what is it doing" is a lifecycle label. The Chat tab replaces that for runs
on the Chat host. It must keep what the terminal tab does well: it is always
clear which run a tab belongs to, and a tab never shows another run's
content.

### State table

The live state is T3's page. Every other state is drawn by Ticketry in the
tab body with the web view hidden.

| State | What the user sees | Trigger | Leaves when |
|---|---|---|---|
| Starting host | "Starting chat host…" with a spinner, at once | Tab opened while the sidecar starts | Ready: Signing in. Failed: Host failed. |
| Signing in | Same placeholder; no extra message under one second | Host ready, no valid cookie | Signed in: Loading thread. Refused twice: Sign-in failed. |
| Loading thread | Skeleton in the shape of a chat | Navigating to the selected thread | Route matches the selected thread: Live. Not found: Thread missing. |
| Switching | The same skeleton, never the previous chat | Another chat tab is selected | The new thread's route is loaded: Live |
| Live | T3's chat page, chrome hidden | Signed in, route matches selection, no overlay | Tab hidden, overlay, host lost, run ended |
| Covered | Tab body blank behind the overlay | A Ticketry modal, popover or palette opens | Overlay closes: Live, focus restored |
| Host unreachable | "Chat host is not responding. The agent may still be running." with Retry | Sidecar stops answering | Reachable again: Loading thread |
| Host failed | What failed, the reason from service health, Retry | Sidecar will not start | Retry: Starting host |
| Version mismatch | "Chat host is version X; this build expects Y". No Retry. | Start-up pin check fails | Fixed outside the tab |
| Sign-in failed | What failed and Retry | Sign-in link refused twice | Retry: Signing in |
| Thread missing | "This chat no longer exists on the chat host", with the run's end state | Thread deleted on T3 | Final for the tab |
| Run ended | The page stays readable; the tab badge shows the end state | Run ended by the rules in 7.4 | Tab closed |
| Active outside Ticketry | Ended badge plus "Active outside Ticketry" | A message arrived on an ended run's thread | Activity stops, or the Conversation is resumed |
| Wandered | A "Back to this chat" control in the tab strip | The page left the selected thread's route | Control pressed: Loading thread |
| Browser development | "Chat opens in the browser" with a link to the thread | No second web view | — |

Rules:

- The web view is never visible while its route differs from the selected
  tab's thread.
- Every non-live state says what happened, why, and what to do next.
- Opening or switching a tab acknowledges within 100 ms: the placeholder
  appears before any process or network work.
- Error states use an icon and text, not colour alone.
- The tab's badge is Ticketry's lifecycle badge, the same component the
  terminal tab uses.
- Focus moves into the chat when its tab is selected, returns to the tab
  strip on the tab chords, and returns to its previous place when an overlay
  closes.

### Review checklist to run on the built tab (Phases 1 and 2)

- Flows: happy path clear; each error state has a recovery; no dead end.
- States: all rows above implemented; loading prevents duplicate launches.
- Feedback: acknowledgment within 100 ms; long start-up shows progress.
- Affordances: Retry and Back look pressable; nothing static looks
  interactive.
- Motion: none beyond the spinner; `prefers-reduced-motion` respected.
- Microcopy: verbs on buttons; errors name the cause and the next step.
- Accessibility: tab chords and close work from inside the chat; focus order
  follows the tab strip; non-live states are readable by a screen reader.

## 10. Phase 4 — phone, and Phase 5 — shipping

### Phase 4 — phone

- Route to the sidecar: Tailscale (`tailscale serve` to the sidecar port), or
  T3 Connect if background push is wanted. Push only comes through T3's
  relay.
- Pairing: Ticketry Settings shows a pairing QR minted with the T3 CLI, with
  a narrow scope where the CLI allows it, and lists or revokes paired
  devices.
- The sidecar stays bound to loopback; the route is what exposes it.
- A phone can message, stop, archive or delete a thread. Section 7.4 says
  what Ticketry does in each case; this phase tests them from a real phone.
- The phone app updates from the App Store while the sidecar is pinned. T3
  rejects protocol mismatches outright, so check compatibility at each pin.

### Phase 5 — shipping in a packaged build

- Ship the pinned executable: as a bundled resource, or downloaded on first
  use and verified against the checksum in the pin file. Node is not needed.
  Check signing and the hardened-runtime entitlements the executable needs.
- Upgrade procedure for the pin: rerun Phase 0A to 0C as a script, re-check
  the selectors, the wire frames, the status mapping and phone pairing.

## 11. Open questions, risks and related work

### Open questions

| # | Question | Default if unanswered |
|---|---|---|
| Q1 | Go-ahead for Phase 0. It downloads the T3 release and runs real agent turns on the user's logins. | Wait. |
| Q2 | D7: is a separate sidecar acceptable, given the user's everyday T3 chats and Ticketry's chats will be two lists on the phone? | Yes, separate sidecar. |
| Q3 | Does the sidecar stop when Ticketry quits? Terminal runs survive a restart today. | Stops with Ticketry, relying on T3's recovery, unless Phase 0A step 6 fails. |
| Q4 | A message arrives from the phone on a thread whose Ticketry run has ended. | As in 7.4: the run stays ended and is marked "Active outside Ticketry". |
| Q5 | If only candidate B passes G1, is a run credential visible in the transcript acceptable? | No. Phase 3 waits. |
| Q6 | Default host once Phase 3 is done. | `terminal` until the user changes it. |
| Q7 | Is the Chat host desktop-only? | Yes. Browser development shows the link. |

### Risks

- **Private, fast-moving contract.** The WebSocket frames, the snapshot JSON,
  the CLI flags and the page structure are not public API. T3 merges on the
  order of a thousand commits a month in this area. Mitigation: one pin, a
  start-up check, and the Phase 0 script kept as the upgrade test.
- **Per-run authority may not be achievable with stock T3.** G1 exists
  because the launch request has no per-thread MCP or environment field. A
  failure here limits the Chat host to Conversations.
- **Injection is cosmetic.** It hides chrome and does not stop the user from
  reaching other T3 screens. The "Wandered" state handles it.
- **Tauri `unstable`.** The child web view API can change between Tauri
  versions. Ticketry pins Tauri exactly, which contains it.
- **Native view stacking.** A missed overlay case shows a chat page drawn
  over a Ticketry menu. Covered by an overhaul case and the desktop harness.
- **Missed run end.** If the watcher misses a thread ending, the run never
  ends and serial graph runs stall. Covered by the sequence tracking and the
  start-up reconciliation.
- **Global MCP.** It is unauthenticated on the local socket and can change a
  human-only gate. Opening the sidecar to a phone in Phase 4 makes that worth
  closing first.
- **Two stores.** T3 keeps its own database in the sidecar home. Ticketry
  stores only ids that point into it. Never add tables to T3's database.

### Related work not in this plan

A cross-project "needs you" inbox and a per-ticket timeline can be built from
data Ticketry already stores but never queries. The Story prompt promises an
automatic move to Review that no code performs. The `backend-debug` and
`drf-*` skills still describe the removed Python backend.

## 12. What changed in revision 2

| Area | First draft | Now |
|---|---|---|
| T3 commit | Read `b6272f53` | Release commit `d0773a65`; pin records commit, checksum, protocol and migration level |
| Getting T3 | `npm install t3@0.1.14`, needs Node | Download the release archive and verify its checksum; no Node |
| Existing T3 server | Tested in Phase 0 | Dropped (D7) |
| Run authority | Thread id maps to the run | Thread id only locates; an independent per-run credential is required (Gate G1) |
| Launch and stop | CLI | T3 protocol with ids chosen in advance and saved before dispatch (Gate G2) |
| Agent folder | Assumed from the launch flags | Reported by the agent and compared with the launch decision |
| Desktop proof | One chat | Two chats, fast switching, overlay, focus, restart (Gate G3) |
| Web view visibility | Shown when loaded | Shown only when the route matches the selected thread |
| IPC | Assumed denied for the chat web view | Capability scoped to the main web view and tested |
| Cookies | Own data folder | Default store as an optimisation; silent re-sign-in everywhere |
| Run end | Thread stopped or gone | Explicit rules; a finished turn and an unreachable sidecar end nothing |
| Conversations | Tab kind and composer | Host-aware launch, selection, restore, and reopening ended chats |
| Replacement and serial runs | Stop call swapped | Seam finds incumbents on both hosts and confirms cleanup before the next start |
| Tests | Feature map in Phase 2 | Feature map, overhaul case and desktop harness case from Phase 1 |
| Phase 2 size | Large | Larger: adds a Rust client for T3's protocol |
