# T3 chat host for Ticketry — plan

Status: revision 3, 2026-12-07. Phase 0A, 0B and 0C ran the same day (0C on
macOS 27 only, in a standalone Tauri spike), an adversarial review corrected
the gate labels, and Phases 1 to 4 (sections 6 to 11) are revised against the
results. **Gates: G1 Passed (2026-12-08, live on both providers under A″),
G2 Changed, G3 Split (Changed for chat views on macOS 27, Open for the
rest).** On 2026-12-07 the user told us to build every
phase. That answers Q9 (Phase 1 starts with G3's open parts as its first exit
tests); Q3 and Q10 take their recommended answers, and Q8 has a pending
default (section 11).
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
| G1 | Can Ticketry authenticate an individual run? A thread id is visible in the chat URL and on every paired device, so it can locate a run but must not be the credential. | Phase 3 (ticket automation). Phase 2 can ship Conversations without Ticketry MCP if G1 is still open. | **Passed 2026-12-08** (Phase 3 S2): F1–F7 pass live on Claude and Codex under A″, after one fix in place; Q8 is an accepted risk, so S-1 and S-2 are recorded only. See [`g1-results.md`](2026-12-07-t3-chat-host-phase0/g1-results.md). Before that: **Open** (delivery shown, authentication not). Candidate A fails. A′ and A″ deliver a per-run credential on both providers; Codex-to-Codex isolation, cross-run refusal, revocation at run end, idempotent terminate and A″ across a restart are untested. The global `ticketry` exposure needs a design decision: neither proposed mitigation closes it. Section 5, "Phase 0 results". |
| G2 | Can Ticketry recover a launch whose reply was lost? After a crash between T3 accepting the prompt and Ticketry recording the thread, recovery must leave one Ticketry run, one thread and one first prompt. | Phase 2 | **Changed.** Launch dedupe holds by `commandId` (not payload), with T3 alive and across a graceful sidecar restart, for `launchThread` and for `thread.create`. It changes Phase 2: every send persists its `commandId` first; T3 starts runs by itself after a crash unless `continueThreadsAfterServerUpdate` is off; A″ launches in two steps. Untested: T3 SIGKILLed between accept and resend, and any Codex launch. |
| G3 | Does the tab reliably show the selected thread on every supported Mac? That covers two chats, fast switching, overlays, focus, restart, and macOS 11 through current. | Phase 1 | **Split.** *Changed* for chat web views on macOS 27.2.1 (the user's decision, 2026-12-07, to judge on 27 only): sign-in in place, shared cookie, restart, IPC refusal in Ticketry's shape, chrome, two settled switching end states, focus back to `main`. Changed because Ticketry must guard the route itself and hide the chat under overlays. *Open:* overlays and focus restore, the Ghostty tab, the route guard, the reused-view selection race, visibility during a switch, the committed key filter with real keys, the `WebviewWindow` breakage, macOS 11–26. **The user has not decided whether Phase 1 may start with the Open parts as its first exit tests.** Section 5, "Phase 0 results (0C)". |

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

Revision 3: this exit is not fully met. G1 is Open and part of G3 is Open.
They are carried forward as explicit conditions: G1's tests are Phase 3's
entry condition, and G3's open parts become Phase 1's first exit tests only
if the user agrees (Q9). Phases 1 to 4 are revised (sections 6 to 11).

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
Run on macOS 27.2.1 from a scratch `T3CODE_HOME`. The sidecar wrote nothing
to `~/.t3` or `~/Library/LaunchAgents`. The agents it hosted did write to the
user's provider homes: session transcripts under `~/.claude*/projects` and
`~/.codex/sessions`, and two Codex trust entries in `~/.codex/config.toml`
(removed after review; see "Facts the later phases must absorb").

| Step | Result |
|---|---|
| 1 Release | Checksum matches. Migration 130, protocol 2. Built from `c0eed732` (tag `v0.1.14`); provenance names `d0773a65`. |
| 2 Start | Root command starts the server; prefer `t3 serve`. **Stdout prints an admin sign-in credential.** Nothing written to `~/.t3`, no LaunchAgent. |
| 3 Re-check | All confirmed. Cookie name contains the port, so keep one stable port per home. Never run `t3 service install` (fixed per-user label). Strip `VITE_DEV_SERVER_URL` when spawning. Pass `--base-dir` as well as `T3CODE_HOME` to CLI calls. |
| 4 Launch (G2) | **Changed.** An identical resend returns `resumed:true` and creates nothing. A launch whose client died before reading any reply (T3 alive) is adopted by an identical resend; no GET by id was part of that test. Same thread id with a new command id is refused. Dedupe is by `commandId` (plus `threadId`), not by payload, and a rejected command stays rejected. `message.dispatch` deduplicates by `commandId` only: the same `messageId` under a new `commandId` started a second run and re-bound the message row to it. **Post-review:** `thread.create` dedupes the same way, and both dedupes held across a graceful sidecar restart. |
| 4 Stop | `thread.stop` and `run.interrupt` both only interrupt the active run; nothing on the thread records a stop, and the user can keep chatting. `thread.archive` sets `archivedAt`, and T3's web client then redirects that thread's page to `/`. `thread.delete` makes the snapshot 404. |
| 5 Status | Claude only; Codex statuses and request kinds were not observed. Run statuses seen: running, completed, failed, interrupted, cancelled. A pending question or approval shows run `running` plus a pending `runtimeRequests[]` entry of kind `user_input` or `file-change`; `waiting` was not seen. Two turns inside one poll are both visible. Graceful stop during an approval cancels the run and the request (`not_resumable`); no continuation follows. |
| 6 Kill | Agents exit within about 5 s (server log). On restart T3 cancels the run and **starts a `restart-continuation` run by itself**, with a T3-authored user message; the agent repeats work. A follow-up was accepted and queued, not seen to complete. The continuation is controlled by `continueThreadsAfterServerUpdate` (default true, per project). |
| 7 Visibility | Environment servers reach both providers. Claude children get `T3CODE_THREAD_ID`. **Under Codex it is inconsistent** (4 of 6 on `ticketry`-named project entries, 0 of 5 on other names): never rely on it. **T3-hosted agents load the user's own provider config**: the global `ticketry` and `ticketry-pocock` entries were configured and attempted (both failed to connect, since Ticketry was down), plus plugins and claude.ai connectors. Both providers also get T3's own `t3-code` MCP server, which can change MCP servers in `full-access` mode and start threads that inherit the caller's tool overrides. A project-level `ticketry` entry replaced the global one (seen only while the global one was down). |
| 8 Credential (G1) | **Open.** A fails (after a restart, old threads receive the newer run's credential). A′ (one T3 project per run) and A″ (one disabled per-run server switched on per thread) both deliver a credential on Claude and Codex. A″ isolation is shown for a Claude control thread and across providers; Codex-to-Codex is untested. A″ needs a two-step launch (`launchThread` has no `toolOverrides`). T3 refuses tool changes while work is unfinished; on an idle thread an override change detaches the session at once. Ticketry revokes on its side regardless. |
| 9 Folder | `existing_worktree` puts the agent exactly in the worktree; `root` in the project root. Managed `worktree` picks its own folder and branch and must not be used. Use `thread.worktreePath`, not Codex's session cwd. **Post-review:** `thread.create` with `branch` and `worktreePath` records them exactly; no agent turn ran on that path yet. |

**Exit status.** G2 changed. G1 open: A″ stays the working candidate (A′
the fallback, since it fits `launchThread`), and G1's remaining tests become
Phase 3's entry condition. G3 is split by 0C (next section). Phases 1 to 4
are revised in sections 6 to 11.

Still to settle for G1, all needing Ticketry. **Settled 2026-12-08 by Phase 3
S2: every item below passed live on both providers under A″ (F1–F7), and Q8
made the global exposure an accepted risk. Results and evidence:
[`g1-results.md`](2026-12-07-t3-chat-host-phase0/g1-results.md).**

- For each provider, two threads at once in one project each act on their own
  run (Codex-to-Codex under A″ in particular).
- A run's credential is refused when it claims another run's id, including
  through T3's `t3-code` tools.
- Ticketry revokes the credential when the run ends, and a resumed thread of
  an ended run (for example from the phone) can no longer write.
- `terminate_current_run` stays idempotent.
- A″ across a sidecar restart: an old thread gets its own server or none,
  never a newer run's. Per-run server names are never reused.
- **Global authority.** T3-hosted agents are configured with the user's
  global `ticketry` server, which has cross-project authority. Today's global
  mode admits a bare `{"ticketry_mcp_auth":1,"mode":"global"}` handshake with
  no secret. Refusing callers that carry `T3CODE_THREAD_ID` does not close
  this (the listener cannot see the variable, Codex does not reliably carry it,
  and a full-access agent can open `<data-dir>/mcp.sock` itself); separate
  provider homes (`homePath`) remove the config entry but not the socket. A
  boundary needs global mode to require a credential, or the socket to be
  unreachable from sidecar agents (a separate OS user or a sandbox). **This is
  the user's decision (Q8), and it is part of G1's pass condition.**

Facts the later phases must absorb when they are revised:

- **Run end is Ticketry's record, not T3's.** Stop leaves no mark; archive
  bounces the tab; T3 may add runs by itself after a restart (unless
  `continueThreadsAfterServerUpdate` is off).
- **Sidecar start.** Stdout prints an admin sign-in credential (treat it as
  secret). Spawn `t3 serve` with `VITE_DEV_SERVER_URL` removed. Keep the port
  stable (the cookie name contains it). A second server on the same home exits
  with code 78. A managed-policy profile
  (`/Library/Managed Preferences/com.t3tools.t3code.plist`) can refuse start.
  Pass `--base-dir` with `T3CODE_HOME` to every CLI call. Never run
  `t3 service install`.
- **T3-hosted agents load the user's provider configuration.** `~/.claude`
  allow rules override `approval-required` (Bash ran without approval), and
  plugins, claude.ai connectors and the global `ticketry` entries load.
  They also write to it: Phase 0's Codex runs added a `trust_level = "trusted"`
  project entry for each run folder to the real `~/.codex/config.toml`, even
  with a scratch `T3CODE_HOME` (found and removed after review). Per-run
  worktrees would add one entry per run; Phase 2 decides whether to prune them
  at cleanup or isolate `CODEX_HOME`.
- **A Claude MCP registration failure does not stop the session**; wait for
  the first authenticated handshake before treating a run as authorised.
- **A″ specifics.** Launch is `thread.create` (with `toolOverrides`, `branch`,
  `worktreePath`) then `message.dispatch`; tool names become
  `mcp__ticketry-r<n>__…`; `thread.tool-overrides.set` is refused while the
  thread is busy; T3 child threads inherit the run's server.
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
| 11 Sign-in | **Passed, simpler than planned.** `/<env>/<thread>#token=<pairing token>` lands directly on the thread; the token is exchanged in place and the fragment is removed. Without a cookie, any thread route redirects to `/pair` and loses the thread. One sign-in covers every chat view (shared store). The cookie survives a restart in the default store (in a named store too, by run name only). A named store (`data_store_identifier`, macOS 14+) starts empty. In development, Ticketry's page and T3 share the `127.0.0.1` cookie jar in the default store (source only). |
| 12 IPC | **Passed for Ticketry's shape.** `local:true`, `windows:["main"]`, no `remote` refuses both chat views and allows the local page. **A window-scoped capability that names T3's origin grants every chat view in the window.** A web-view-scoped one grants only its view. Tauri injects `__TAURI_INTERNALS__` into T3's page, so the ACL is the only barrier. A stand-in command was used; the development main page (`127.0.0.1:5174`) case is source only. |
| 13 Chrome | **CSS passed, with one more panel; key filter partly shown.** The planned selectors hide header, sidebar and control (gap inferred from column width); the collapse key shows as `data-sidebar-state=collapsed`. T3 also shows a thread details card (`[data-thread-details-panel]`: machine name, branch, "Publish repository", changes), now hidden too. **`on_navigation` does not see in-app route changes**: `history.pushState` moved a chat to `/draft/<id>` and the policy saw nothing. It refuses off-origin navigations. `window.open` returned `null` only because no new-window handler is installed. The spike's key filter swallowed a synthetic ⌘N (⌘K had no clean control); the committed filter has not run in a web view. |
| 14 Two chats | **Settled end states pass.** After forty hide/show/focus cycles at 40 ms and an 800 ms settle, in both end states the last-shown chat was the only unhidden chat view and held AppKit's first responder; nothing was sampled mid-loop. Focus moves back to the main web view on request. A hidden view is not unhidden by its own page load (this does not test the reused-view selection race). `navigate` retargets a view; closing one leaves the other working. Chat views stack above `main`. **Not covered:** the Ghostty tab, a real Ticketry overlay, real keyboard input, mid-switch visibility. |
| 15 Browser | **Partly covered.** A fresh named store stood in for a fresh profile and followed the token link to the thread. A real browser was not tested (no Playwright here); it moves to Phase 1. |

**Exit status.**

- **G3 split.** Changed for chat web views on macOS 27.2.1 (the user's
  decision to judge on 27 only). Phase 1 must add a route guard and hide chats
  under overlays.
- **Open:** overlays and focus restore, the Ghostty tab, the route guard, the
  reused-view selection race, visibility during a switch, the committed key
  filter with real keys, the `WebviewWindow` breakage, macOS 11–26. Moving
  these into Phase 1's exit is **not yet the user's decision**; section 3
  says the gated phase waits for its gate.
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
  - Keep the key filter (Cmd only; letter from `e.key`, `e.code` only when
    `e.key` is not a Latin letter) and run it with real keys. Keep the
    `on_navigation` origin policy, and add a new-window handler.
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

**Entry condition.** G3 is split (section 3). Phase 1 starts only when the
user agrees that G3's open parts become this phase's first exit tests (Q9).
They are listed under "Exit" and run before anything else is built on the
tab.

### Native side (app tier, narrow host commands)

- **One chat web view per open chat tab**, created with `Window::add_child`
  and hidden while its tab is not selected. This is the shape 0C tested. A
  single reused view would add a selection race 0C did not exercise. The LLD
  sets a cap on live views (the oldest hidden one is closed and reloads when
  reselected). Commands: create, place, show, hide, navigate, close.
  Modelled on the native terminal placement commands.
- **It is visible only when three things are true:** it is signed in, the
  **route guard** reports that its route is the thread of the currently
  selected tab, and no Ticketry overlay is open. Page-load events are not
  enough: `on_navigation` does not see in-app route changes (0C step 13).
- **Route guard.** Ticketry owns it, and it runs continuously while a chat is
  visible. Phase 1 starts by testing both options and the LLD picks one, or
  both:
  - a route lock in the init script: record the thread path at document start,
    wrap `pushState`/`replaceState` and handle `popstate` to snap back;
  - a poll of `location.pathname` through `eval_with_callback` while the chat
    is visible, navigating back on drift. It also catches reloads and a failed
    lock.

  Drift snaps back on its own (section 9, "Returning"). A drift to `/` while
  the thread is archived is a run end, not drift.
- **Sign-in.** Whenever a view lands on `/pair`, navigate it to
  `/<env>/<thread>#token=<fresh one-time token>`. The token is exchanged in
  place and the fragment is removed. The `/pair` page is never shown.
- **Init script and chrome.** Each chat view runs
  `2026-12-07-t3-chat-host-phase0/chrome/t3-chat-init.t3-0.1.14.js` (the CSS
  is inlined; the `.css` file is its readable twin). Its key filter has not
  run in a web view yet; Phase 1 runs it with real keys, including a non-US
  layout. It leaves some T3 chords to the route guard and blocks composer bold
  with ⌘B (listed in the file).
- **Navigation policy.** `on_navigation` refuses anything outside the
  sidecar's origin. A new-window handler opens http(s) links in the system
  browser and refuses everything else. Never define `window.desktopBridge`.
- **IPC.** Every Ticketry capability is scoped by web view label
  (`"webviews": ["main"]`). No `remote` entry is ever added to a window-scoped
  capability: 0C showed that grants every chat view in the window. A test
  proves a chat view is refused, with the main page on the development URL
  (`127.0.0.1:5174`, same host as T3; refusal there is source only).
- **Commands move to `tauri::Webview`.** With a child web view in `main`,
  every command that takes `tauri::WebviewWindow` fails (about 40 uses under
  `studio/src-tauri`, source only). They move to `tauri::Webview` and gate on
  the web view label.
- **Cookies.** Chat views use a named store
  (`data_store_identifier`, macOS 14+), so T3's session never shares a jar with
  Ticketry's page (in development both are on `127.0.0.1`). Older macOS uses
  the default store. A missing or expired cookie leads to an in-place sign-in.
  Sessions persist across launches; they are not revoked at start-up, or every
  launch would sign in again. The sidecar port is stable, because the cookie
  name contains it.
- **macOS.** 0C ran on macOS 27.2.1 only. Phase 1 is development-only and
  runs on 27. Before Phase 5 ships, either the oldest supported macOS
  (`minimumSystemVersion` is 11.0) is tested, or the minimum is raised (Q10).
- **Bounds.** Taken from the tab body's DOM rectangle. Chat views share the
  main web view's coordinates, and on macOS 27 content runs under the title
  bar.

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

- Chat views draw above `main`, so no Ticketry overlay can cover one. While a
  Ticketry modal, popover or command palette is open, the visible chat is
  hidden, following the ordering rules the native terminal already uses
  (overhaul case 124). When the overlay closes, focus returns to where it was
  before.
- **Ticketry's chords from inside the chat need a native path.** Ticketry's
  chords are `keydown` listeners in `main`
  (`studio/src/app/navigation/useGlobalKeymap.ts`), which never fire while a
  chat view is first responder, and the chat has no IPC. Reuse the Ghostty
  precedent: the native terminal classifies Studio chords natively
  (`native_terminal/chords.rs`, `muxed_ghostty_studio_chord`) and emits the
  `native-terminal-chord` event that `nativeTerminalChords.ts` handles. Phase
  1 adds an AppKit local key monitor, active only while a chat view is first
  responder, that uses the same classifier and event. Tested with real key
  presses.

### Browser development (`bun run web`)

There is no second web view and framing is forbidden, so the tab shows a link
that opens the intended thread in the browser. A real browser's sign-in from
`/<env>/<thread>#token=…` is checked once here (0C used a named store
instead).

### Tests and project rules, in this phase

- Feature-map entry `docs/feature-map/agent-chat.md` with an `Editions:`
  line, and its suite `studio/e2e/features/agent-chat.spec.ts`. The browser
  suite covers the tab, the placeholders and the link. Run
  `bun run --cwd studio test:e2e:feature agent-chat`; the drift check passes.
- A numbered case in `studio/docs/overhaul-acceptance.md` for chat-tab
  occlusion and selection, run through `bun run --cwd studio test:overhaul`.
- A desktop harness case of its own for the two-chat scenario
  (`bun run --cwd studio test:e2e:desktop`): native focus, stacking, and the
  visible thread sampled during every switch cycle, not only after.
- `bun run typecheck`, `bun run --cwd studio test`,
  `bun run --cwd studio build`.

### Exit

First, G3's open parts, each with a test:

- a Ticketry overlay over a visible chat, and focus restored when it closes;
- rapid switching between two chats and a Ghostty terminal tab, sampled every
  cycle: never the wrong thread, never a stray view;
- a load that finishes after its tab was deselected stays hidden;
- the route guard snaps back from a thread link, the related-thread control,
  `history.pushState` and a reload; an archive is reported as a run end;
- the committed key filter with real key presses, including a non-US layout;
  ⌘K tested alone;
- tab-next, tab-previous and close from inside the chat, with real keys;
- the `WebviewWindow` to `Webview` command migration, with the existing
  command suites passing;
- IPC refusal with the main page on the development URL;
- the new-window handler.

Then the feature:

- The chat tab shows the selected thread; composer and approvals work; chrome
  is hidden.
- Terminal tabs behave exactly as before.
- The section 9 review checklist has been run on the built tab.

Size: medium to large. The route guard, the command migration and the native
chord path were not in the first estimate.

## 7. Phase 2 — Ticketry owns the sidecar, launch and recovery (Conversations)

What the user gets: starting a Conversation with host "Chat" just works.
Ticketry starts the sidecar, creates the thread, opens the chat, shows the
usual status badge, and can find the chat again after it ends.

G2 is Changed (section 3), so this phase carries its changes. G1 is Open, so
Conversations ship without a per-run Ticketry MCP server. They still load the
user's global `ticketry` entry (section 5, step 7); see Q8.

### 7.1 Sidecar supervision

- A new crate in the `execution` tier, named for what it does (for example
  `ticketry-t3-host`), wired in the `app` tier, with public items exported
  only from `lib.rs`.
- It follows the planner and Codex app-server patterns: started once the
  data-directory guard is owned; endpoint published through
  `RuntimeStartupConfiguration`; restart with backoff; failure reported
  through service health.
- **Spawn.** `t3 serve` (it forces no browser and no project bootstrap),
  with `T3CODE_HOME` set to a folder inside Ticketry's data directory,
  `VITE_DEV_SERVER_URL` removed from the environment, and telemetry off.
- **Port.** From an environment variable with a fixed default, and stable
  across restarts: T3's cookie name contains the port.
- **Stdout is secret.** It prints an admin sign-in URL. Log capture redacts
  it or drops stdout.
- **Health messages.** Exit code 78 means another server owns the home. A
  managed-policy profile (`/Library/Managed Preferences/com.t3tools.t3code.plist`)
  can refuse to start. Both map to their own service-health message.
- **CLI.** Every `t3` call passes `--base-dir` as well as `T3CODE_HOME`
  (inside a linked git worktree, bare calls ignore the home). `t3 service
  install` is never run: its LaunchAgent label is fixed per user.
- **Adopt a running sidecar (Q3).** The sidecar keeps running after Ticketry
  quits. On start, Ticketry reads `<T3CODE_HOME>/userdata/server-runtime.json`.
  If the pid there is alive and answers on the pinned port and version, it
  adopts that server instead of spawning a second one (which would exit 78).
  A stale file, a dead pid or a version mismatch means spawn. An adopted
  server's stdout is not Ticketry's, so the bearer token comes from the CLI,
  not from stdout. **Since 2026-12-23** a sidecar nobody uses rests: it is
  stopped, Ticketry holds its port, and the first use starts it again. Q3's
  concern does not arise, because a sidecar with a turn in progress, a pending
  approval, a schedule or a client of its own never rests (feature map,
  Agent chat, *Resting sidecar*).
- **Continuation after a crash.** T3 starts a restart-continuation run by
  itself when `continueThreadsAfterServerUpdate` is true (the default), and
  the agent repeats work. Recommended: set it false in the sidecar's settings
  and test that no continuation follows a SIGKILL. The watcher still tolerates
  runs it did not start (7.4).
- One file holds the pin: version, commit, archive checksum, protocol
  version, migration level. Start-up refuses anything else with a clear
  message.
- In this phase the executable's path comes from a development setting.
  Bundling is Phase 5.

### 7.2 Launch and stop by protocol

The CLI is not used to start or stop threads. It has no stop, and its start
leaves a window in which T3 holds a running thread Ticketry never recorded.

- **Client.** A small Rust client for T3's WebSocket protocol, version 2
  exactly. It mints a WebSocket ticket (`POST /api/auth/websocket-ticket` with
  the bearer token), answers `Ping` with `Pong`, and acknowledges `Chunk` with
  `Ack`. Calls, with their recorded frames in the Phase 0 folder:
  - `orchestration.launchThread`: Conversations in this phase;
  - `thread.create` then `message.dispatch`: the A″ path (Phase 3), and
    follow-up messages;
  - `run.interrupt`, `thread.tool-overrides.set`;
  - `server.updateSettings` (needs provider-manage scope): seeding provider
    instances and settings, and A″'s per-run servers in Phase 3;
  - `GET /api/orchestration/threads/:id` for snapshots.
- **Order of operations.** Ticketry chooses every id — thread, each
  `commandId`, each `messageId` — and saves them with the intended launch
  **before** the first send. This extends the existing launch claim and launch
  effect records. Dedupe is by `commandId`, so a retry reuses the saved
  `commandId`. A command T3 rejected stays rejected for that `commandId`; that
  launch fails visibly, and a new attempt mints new ids.
- **Recovery.** On restart, a launch with no recorded outcome is resolved by
  asking T3 for the thread by its pre-chosen id first (a provider disabled
  after the crash would refuse a resend):
  - thread missing: resend the first command with its saved ids;
  - thread present but no first user message (the A″ two-step can stop
    between its commands): resend `message.dispatch` with its saved ids;
  - thread and first message present: adopt.
- **Folder.** Every launch names an explicit workspace
  (`existing_worktree`, or `worktreePath` on `thread.create`). Managed
  `worktree` is never used. The `thread.worktreePath` T3 reports must equal the
  launch decision or the launch is failed and cleaned up. For Codex,
  `providerSessions[].cwd` is the shared app-server's and is ignored.
- **End and cleanup.** A stop is invisible in T3, and the thread stays usable
  afterwards. So cleanup means: Ticketry records the end; it interrupts any
  active run with `run.interrupt`; a snapshot confirms no run is active; from
  Phase 3 it revokes the run's credential on its own side and, once the thread
  is idle, removes the per-run server with `thread.tool-overrides.set`, which
  detaches the session at once. Ending does not archive: an archived thread's
  page redirects to `/`, and the ended chat must stay readable.

Acceptance, on Claude and on Codex:

- a lost reply with T3 alive, and with the sidecar SIGKILLed between accept
  and resend, recovered by GET first: one Ticketry run, one thread, one first
  prompt, and no continuation run when the setting is off;
- the same for the two-step `thread.create` path, including a crash between
  its two commands;
- a follow-up message resent after a crash creates no second run.

### 7.3 Host seam and records

D6 lets the data model change freely.

- Launch decision and launch material gain `host`.
- `agent_run` records the host and, for `t3_thread`, the T3 environment id,
  thread id and `cwd` (from `thread.worktreePath`; handoff continues a live run
  only when `agent_run.cwd` matches). Pending `commandId`s for the launch and
  every dispatch are recorded before sending. Migration first, then the
  SeaORM entity, then Seaography registration. No hand edits to generated SDL
  or bindings.
- `terminal_session` (`agent_terminal_sessions`) stays tmux-only. A
  `t3_thread` run has no session row, so nothing may infer "no session row" as
  "no agent".
- A host-neutral seam sits above `TerminalLaunchRuntime` with four
  operations: start a run on its host, find a work item's live runs, end a
  run and confirm cleanup (7.2), and deliver a follow-up message. Two
  implementations. Every call site that hard-wires tmux today goes through
  it; the list is in
  `2026-12-07-t3-chat-host-phase0/source-reports/read_ticketry-citations.md`
  (among them `run_now/launcher.rs`, `reconciliation/service.rs`,
  `replacement.rs`, `execution/live_session_prompt_delivery/mod.rs`,
  `graph_run_service/pipeline.rs`, `desktop/commands.rs`,
  `desktop/rust_runtime_launch.rs`, `graphql-schema/query_root.rs`,
  `temporary_profile/journal.rs`, the development adapter's `recovery.rs`, the
  merge-preparation launcher and the MCP crate).

### 7.4 Status and when a run ends

A watcher polls the snapshot endpoint for each live `t3_thread` run, with a
bearer token and the protocol header. T3 run ids are deterministic
(`run:thread:<threadId>:ordinal:<n>`), so the watcher tracks the last ordinal
and snapshot sequence per thread; two turns between polls are both accounted
for. It reports through `LifecycleService::apply_lifecycle_fact`.

Mapping, from Phase 0 step 5 (Claude). **Codex's statuses and request kinds
are observed before the LLD** and added here.

| T3 snapshot | Ticketry lifecycle fact |
|---|---|
| Newest run `preparing`, `queued` or `starting` | `session_start`, then `turn_start` |
| Newest run `running`, no pending request | `turn_start` or `tool_use` |
| A pending `runtimeRequests[]` entry of an approval kind (`file-change` seen) | `permission_required` |
| A pending `runtimeRequests[]` entry of kind `user_input` | `awaiting_input` |
| Newest run `completed` or `interrupted` | `turn_complete` |
| Newest run `cancelled`, with requests `cancelled` / `not_resumable` (graceful sidecar stop) | `turn_complete`, and the pending approval is shown as lost |
| Newest run `failed` | `error` |
| A run Ticketry did not request (`restartContinuationOfRunId` set, or a message from the phone) | Same rows; it belongs to the same Ticketry run |
| No active run | `idle` |

"Needs you" comes from pending `runtimeRequests`, never from run status: the
run stays `running` while it waits.

**A finished turn does not end the Ticketry run.** The thread stays open for
another message, exactly as a terminal run stays alive while its tmux session
exists. A Ticketry run on the Chat host ends only in these cases:

| Cause | Who records the end |
|---|---|
| Ticketry ends it: the user ends it, replacement, `terminate_current_run`, or a graph run is cancelled | Ticketry, then cleanup as in 7.2 |
| The thread is archived (`archivedAt` set) or deleted (snapshot 404 `thread_not_found`) on T3, for example from the phone | The watcher, once a snapshot shows it |

A stop from the phone or T3's web client is **not** an end: T3 records
nothing, the turn shows as interrupted, and the Ticketry run continues.

The end is published through the transaction variants production already
uses, `apply_terminal_fact_in` and `apply_terminal_fact_in_observed`, with an
origin that names the host. (`apply_terminal_fact` and `_attributed` are
called only from tests.)

**An unreachable sidecar ends nothing.** Liveness is unknown. The run is
shown as "Chat host unreachable", serial graph runs do not advance, and the
watcher reconciles when the sidecar is back. A reconciliation pass also runs
at start-up.

**After a run ends** the thread stays readable. If someone later sends a
message to that thread from the phone, T3 will run it; stock T3 gives
Ticketry no way to refuse. Default behaviour, to be confirmed as Q4: the
ended run stays ended and Ticketry marks the chat "Active outside Ticketry".
Whether that agent still has Ticketry authority depends on Ticketry-side
revocation (Phase 3) and on the global-authority decision (Q8), not on T3
settings. A Conversation can be resumed as a new run on the same thread; a
ticket cannot.

The frontend's "Stalled" rule (60 seconds without terminal output, overhaul
case 85) does not apply to `t3_thread` runs.

Acceptance: a sidecar outage during a pending approval, two turns between
polls, a phone stop that leaves the run live, and a phone archive that ends
it.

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
  open the readable chat in the tab (ending never archives). A thread archived
  or deleted on T3 shows the section 9 state instead.
- The Conversation composer gains a host choice with the default from
  settings. Settings gains the default host.
- Sign-in is automatic and silent.

Acceptance: switch between a terminal Conversation and a chat Conversation;
restore the selection after a restart; reopen an ended chat.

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
correct badges through working, waiting, done and failed on both providers,
survives a lost reply and a sidecar SIGKILL, ends only by the rules in 7.4,
and can be reopened after it ends.

Size: large. The protocol client, the seam and the end-of-run rules are the
bulk.

## 8. Phase 3 — tickets

**Entry condition: G1 passes.** Met 2026-12-08: the tests in section 5
("Still to settle for G1") passed against Ticketry on Claude and Codex under
A″, and Q8 is decided (accepted risk). One fix was made in place: run-server
settings calls use their own session with `providers:manage` and
`orchestration:read`. See
[`g1-results.md`](2026-12-07-t3-chat-host-phase0/g1-results.md).

What the user gets: a ticket stage can run on the Chat host, and the workflow
advances exactly as it does on the terminal host.

- **Run authority (A″).** Each run gets its own disabled environment server
  `ticketry-r<n>` holding an independent credential (`sensitive`), switched on
  for its thread only by `thread.create {toolOverrides}`. Names are never
  reused. The handshake rule is unchanged: a run id plus that credential,
  never falling back to global. A Claude MCP registration failure does not
  stop the session, so **the run counts as authorised only after its first
  authenticated handshake.** Tool names become `mcp__ticketry-r<n>__…`;
  prompts and docs that name Ticketry's tools must allow for that. A′ (one T3
  project per run, with `launchThread`) is the fallback if A″ fails a G1 test.
- **The credential is run-wide.** Threads the agent creates through T3's own
  `t3-code` MCP inherit the run's server. Ticketry revokes on its side at run
  end whatever T3 threads exist. G1's tests include an agent trying
  `t3_mcp_server_update` to switch on or rewrite another run's server; if
  that works, ticket runs do not use `full-access`, or T3's own MCP is turned
  off for sidecar threads if a setting allows it.
- **Global authority.** Whatever Q8 decides is built before the first ticket
  run, and tested with Ticketry's global server up, on both providers.
- **Worktrees.** A ticket's thread goes into the worktree's T3 project with
  `thread.create {worktreePath, branch}` (A″), and the reported folder and the
  agent's real cwd are verified on the first turn. Managed `worktree` is never
  used.
- **Prompts.** The stage prompt from `compose_task_prompt` is the first
  message. Follow-up handoff prompts go through the seam's deliver operation
  as `message.dispatch`, with the `commandId` and `messageId` saved before
  sending and reused on retry (a new `commandId` with an old `messageId` starts
  a second run).
- **Provider and model.** Launch-binding provider, model, reasoning and
  profile map to T3's model selection, runtime mode and interaction mode. The
  sidecar's provider instances are seeded at start-up. **Runtime mode does not
  enforce approvals:** T3-hosted agents load the user's `~/.claude` and
  `~/.codex`, whose allow rules override `approval-required`, and whose
  plugins and connectors load. Whether the sidecar gets its own provider homes
  (`homePath`, separate logins) is part of Q8.
- **Replacement.** Replacement asks the seam for the work item's live runs on
  **both** hosts, ends each, and waits for confirmed cleanup (7.2: end
  recorded, no active run, credential revoked) before the new agent starts.
  T3 child threads of the old run count as part of it. Today replacement looks
  only at terminal-session rows, so without this change a chat run would keep
  going beside its replacement.
- **Serial progression.** The claim and retry checks read liveness through
  the seam, not through session rows. A sidecar outage blocks progression
  until reconciled. **Deviation (Phase 3 LLD D-28):** the order is fixed as
  readiness first. While the host is down a launch is refused
  `chat_host_unavailable` and nothing is written. Once the host is back but the
  previous run's cleanup is pending, it is refused `previous_run_unconfirmed`.
  After the cleanup confirms, the next run starts.
- **Default.** The default host is a setting; the launch picker can override
  it per run.
- **ADRs.** A new ADR records that a `t3_thread` run lets T3 drive Codex
  through its own app-server, which ADR 0012 forbids for the resident
  app-server. ADR 0013's one-live-agent rule is restated as host-independent.
- **Thread titles** start with the ticket key.

Acceptance cases:

- Replacement from terminal to chat, and from chat to terminal. The next
  agent starts only after Ticketry has confirmed the previous one's cleanup.
- A serial retry after a sidecar outage, in D-28's order: refused
  `chat_host_unavailable` with nothing written while the host is down, then
  `previous_run_unconfirmed` while the previous run's cleanup is pending,
  then a start on Chat once it confirms.
- One Story goes from Ideas through its stages to Review on the Chat host,
  including an agent-origin transition through MCP and a human-only gate.
- An ended run's thread, resumed from the phone, cannot write to Ticketry.

Size: large.

**Status (2026-12-08): acceptance landed (S7).** The four cases are
deterministic overhaul-926 to overhaul-930, with a fake chat host
(`ticketry-agent-execution` `tests/it/chat_host_acceptance.rs` and
`ticketry-mcp` `tests/chat_host_acceptance.rs`). The opt-in live file
`src-tauri/tests/ticket_chat_acceptance_live.rs` runs the same cases plus
Chat as the default on a ticket with no task worktree against the pinned
`t3`, with a scripted terminal side. It ran signed out on Claude only, so steps
that need an agent turn were not exercised. All six live cases pass after the
S7 cleanup fix. The first live run found that a cleanup pending across a
sidecar SIGKILL never confirmed after the restart ("the thread did not go
idle"). There were two causes:
- A Ticketry database newer than the T3 home handed out `ticketry-r1` again.
  Old threads in T3's store still switch that name on, so they were read as the
  run's children; one SIGKILLed earlier is stuck `queued`.
- A turn left `queued` by a SIGKILL has no process left to settle it.

Fix: reconcile tombstones every run-server name a thread in T3's shell snapshot
names, switched on or off. Cleanup treats a turn as stopped only when T3 holds
it: `queued` with `queueHeld: true` and no `startedAt`. T3's restart recovery
re-queues in-flight runs held, and only a person's send releases one. An unheld
queued turn could still be started by the live sidecar, so it is waited for.
No wall clock is compared. A turn reported running or
streaming before the restart is still interrupted and waited for, and the slow
tick's retry remains its way out, so a second agent never starts beside a live
one. Deviation from D-3:
reconcile now reads the thread list before the settings, and while it cannot,
no name is handed out and Chat launches are refused. A row past the live
retries stays `interrupted` until the slow tick's recovery pass confirms it;
the LLD defines no later state. Live, D-28's middle step (`previous_run_unconfirmed`)
now appears only for a cleanup that cannot confirm, such as a busy turn, which
needs a signed-in provider. A settled turn's cleanup confirms within the
retry's own end, and the retry starts on Chat. Overhaul-928 keeps the middle
step with its host fake, and `ticketry-chat-host` `run_cleanup_restart_tests.rs`
covers the real host across a restart. Results are in
`.scratch/t3-chat-host/phase-3/evidence/S7-acceptance.md`.

## 9. Chat tab — interaction notes

### What is there today

Agent work is shown only as a raw terminal. There is no structured view of
messages, tool calls or approvals; approving means typing into the terminal;
"what is it doing" is a lifecycle label. The Chat tab replaces that for runs
on the Chat host. It must keep what the terminal tab does well: it is always
clear which run a tab belongs to, and a tab never shows another run's
content.

Critique of revision 2's table against Phase 0 (interaction-design skill):

- *Visibility.* "Switching" drew a skeleton for every switch. With one view
  per open chat, an already-loaded chat can be shown at once; the skeleton is
  for first loads only.
- *Feedback / mental model.* "Wandered" asked the user to press "Back to this
  chat" after the page drifted. The route guard can snap back by itself, so
  the user should not have to repair what Ticketry can detect. The control
  stays only as a fallback when snapping back keeps failing.
- *Mapping.* An archive sends T3's page to `/`. Revision 2 would have shown
  that as Wandered; it is a run end.
- *Consistency.* Revision 2 assumed tab chords work inside the chat. They need
  a native path (section 6); without it the chat traps the keyboard.
- *Protect the user's work.* The key filter blocks ⌘B, which T3's composer
  uses for bold. Listed as a known cost.
- *Visibility of system state.* A stop from the phone is not an end; the
  tab must not show "ended" for it.

### State table

The live state is T3's page. Every other state is drawn by Ticketry in the
tab body with the web view hidden. T3's `/pair` page and any route other than
the selected thread's are never shown.

| State | What the user sees | Trigger | Leaves when |
|---|---|---|---|
| Starting host | "Starting chat host…" with a spinner, at once | Tab opened while the sidecar starts | Ready: Signing in or Loading thread. Failed: Host failed. |
| Signing in | Same placeholder; no extra message under one second | The view landed on `/pair` | Guard reports the thread's route: Live. Refused twice: Sign-in failed. |
| Loading thread | Skeleton in the shape of a chat | First load of this tab's view, or a view reloaded after the live-view cap closed it | Guard reports the thread's route: Live. Not found: Thread missing. |
| Live | T3's chat page, chrome hidden | Signed in, guard reports the selected thread's route, no overlay | Tab deselected, overlay, drift, host lost, thread archived or deleted |
| Hidden (not selected) | Nothing; another tab is shown | Another tab selected | Reselected: Live at once if the guard still reports its route, otherwise Loading thread |
| Returning | The skeleton, never the drifted page | Guard sees a route other than the thread's (link, related thread, ⌘Z, reload) | Snapped back: Live. Two failed snaps within 10 s: Wandered. |
| Wandered (fallback) | Skeleton plus "This chat left its thread" and a "Back to this chat" button | Snapping back failed twice | Button: Returning |
| Covered | Tab body shows the skeleton behind the overlay | A Ticketry modal, popover or palette opens | Overlay closes: Live, focus restored to where it was |
| Host unreachable | "Chat host is not responding. The agent may still be running." with Retry | Sidecar stops answering | Reachable again: Loading thread |
| Host failed | What failed, the reason from service health (home in use, blocked by policy, …), Retry | Sidecar will not start | Retry: Starting host |
| Version mismatch | "Chat host is version X; this build expects Y". No Retry. | Start-up pin check fails | Fixed outside the tab |
| Sign-in failed | What failed and Retry | Sign-in refused twice | Retry: Signing in |
| Thread archived | "This chat was archived on the chat host", with the run's end state | Snapshot shows `archivedAt` (T3's page would bounce to `/`) | Final for the tab |
| Thread missing | "This chat no longer exists on the chat host", with the run's end state | Snapshot 404 | Final for the tab |
| Run ended | The chat stays live and readable; the tab badge shows the end state | Run ended by Ticketry (7.4); ending never archives | Tab closed |
| Active outside Ticketry | Ended badge plus "Active outside Ticketry" | A message arrived on an ended run's thread | Activity stops, or the Conversation is resumed |
| Browser development | "Chat opens in the browser" with a link to the thread | No second web view | — |

A stop from the phone has no state of its own: the turn shows as interrupted
in T3's page, and the badge goes to `turn_complete` then `idle`.

Rules:

- The web view is never visible while the guard's route differs from the
  selected tab's thread.
- Every non-live state says what happened, why, and what to do next.
- Opening or switching a tab acknowledges within 100 ms: the placeholder
  appears before any process or network work, and an already-loaded chat is
  shown without one.
- Error states use an icon and text, not colour alone.
- The tab's badge is Ticketry's lifecycle badge, the same component the
  terminal tab uses. "Needs you" on the badge comes from a pending runtime
  request.
- Focus moves into the chat when its tab is selected. Ticketry's tab chords
  work from inside the chat through the native chord path (section 6). Focus
  returns to its previous place when an overlay closes.
- Known cost: ⌘B does not toggle bold in T3's composer.

### Review checklist to run on the built tab (Phases 1 and 2)

- Flows: happy path clear; each error state has a recovery; no dead end;
  drift recovers without the user's help.
- States: all rows above implemented; loading prevents duplicate launches;
  `/pair` and drifted pages never visible, checked by sampling during
  switches.
- Feedback: acknowledgment within 100 ms; long start-up shows progress.
- Affordances: Retry and "Back to this chat" look pressable; nothing static
  looks interactive.
- Motion: none beyond the spinner; `prefers-reduced-motion` respected.
- Microcopy: verbs on buttons; errors name the cause and the next step.
- Accessibility: tab chords and close work from inside the chat with real
  key presses (native path); focus order follows the tab strip; non-live
  states are readable by a screen reader.

## 10. Phase 4 — phone, and Phase 5 — shipping

### Phase 4 — phone

- Entry condition: the global-authority boundary (Q8) is built. A paired
  phone reaches agents that are configured with the user's global `ticketry`
  server.
- Route to the sidecar: Tailscale (`tailscale serve` to the sidecar port), or
  T3 Connect if background push is wanted. Push only comes through T3's
  relay.
- Pairing: Ticketry Settings shows a pairing QR minted with the T3 CLI
  (`--base-dir` and the sidecar home), with a narrow scope where the CLI
  allows it, and lists or revokes paired devices.
- The sidecar stays bound to loopback; the route is what exposes it.
- From a real phone, test each case in 7.4: a message continues the run; a
  stop only interrupts the turn and the Ticketry run continues; an archive or
  delete ends the run; a message on an ended run's thread marks it "Active
  outside Ticketry" and has no Ticketry authority.
- The phone app updates from the App Store while the sidecar is pinned. T3
  rejects protocol mismatches outright, so check compatibility at each pin.

### Phase 5 — shipping in a packaged build

- Ship the pinned executable: as a bundled resource, or downloaded on first
  use and verified against the checksum in the pin file. Node is not needed.
  Check signing and the hardened-runtime entitlements the executable needs.
- The macOS decision (Q10) is made: the oldest supported version is tested,
  or the minimum is raised.
- Upgrade procedure for the pin: rerun Phase 0A to 0C as a script, re-check
  the selectors and the init script, the wire frames, the status mapping,
  phone pairing, and `continueThreadsAfterServerUpdate`.

## 11. Open questions, risks and related work

### Open questions

| # | Question | Default if unanswered |
|---|---|---|
| Q1 | Go-ahead for Phase 0. | Answered: Phase 0 ran, 2026-12-07. |
| Q2 | D7: is a separate sidecar acceptable, given the user's everyday T3 chats and Ticketry's chats will be two lists on the phone? | Yes, separate sidecar. |
| Q3 | Does the sidecar stop when Ticketry quits? Terminal runs survive a restart today. A graceful stop cancels the in-flight turn and any pending approval (`not_resumable`) with no continuation. | **Answered 2026-12-07 (recommended default, under the user's "do all the phases"): keep it running.** Ticketry adopts a running sidecar on start (7.1). |
| Q4 | A message arrives from the phone on a thread whose Ticketry run has ended. | As in 7.4: the run stays ended and is marked "Active outside Ticketry". |
| Q5 | If only candidate B passes G1, is a run credential visible in the transcript acceptable? | No. Phase 3 waits. |
| Q6 | Default host once Phase 3 is done. | `terminal` until the user changes it. |
| Q7 | Is the Chat host desktop-only? | Yes. Browser development shows the link. |
| Q8 | **Global authority.** T3-hosted agents are configured with the user's global `ticketry` server, and global mode needs no secret. Require a credential for global mode, or make the socket unreachable from sidecar agents (separate OS user or sandbox)? Separate provider homes (`homePath`) only remove the config entry. | **Answered 2026-12-08: accepted risk.** The user: "YOLO, I don't care for now about security." Phase 3 builds no global-mode credential, sandbox or separate OS user; sidecar agents still get their per-run server for workflow authority. The global exposure stays listed under Risks. G1's functional tests still gate Phase 3; its security-only checks are recorded, not blocking. |
| Q9 | May Phase 1 start with G3's open parts (overlays, Ghostty tab, route guard, mid-switch sampling, real-key filter, `WebviewWindow` migration) as its first exit tests? | **Answered 2026-12-07: yes** (the user: "Do all the phases"). |
| Q10 | macOS support for the Chat host: test the oldest supported version (11.0), or raise the minimum (the named store needs 14)? | **Answered 2026-12-07 (recommended default): the Chat host needs macOS 14 or later.** The terminal host keeps Ticketry's existing minimum; on older macOS the Chat host is not offered. |
| Q11 | Phase 4: how does the phone reach the sidecar, and is a live phone test run? | **Answered 2026-12-08: skip the live phone test.** Pairing and the Settings screen are built; the real-phone cases stay open. |
| Q12 | Phase 5: bundle the pinned executable or download it? | **Answered 2026-12-08: download on first use**, verified against the pin file's sha256. No signing identity is required for this. |

### Risks

- **Private, fast-moving contract.** The WebSocket frames, the snapshot JSON,
  the CLI flags and the page structure are not public API. T3 merges on the
  order of a thousand commits a month in this area. Mitigation: one pin, a
  start-up check, and the Phase 0 script kept as the upgrade test.
- **Per-run authority is delivered but not yet authenticated.** A′ and A″
  deliver a per-run credential. Still open: Codex-to-Codex isolation,
  cross-run refusal (including through T3's own `t3-code` tools), revocation
  at run end, A″ across a restart, and the global exposure (Q8). A failure
  limits the Chat host to Conversations.
- **Global MCP is exposed from the first chat run.** Every T3-hosted agent is
  configured with the user's global `ticketry` server, which is
  unauthenticated on the local socket and can change a human-only gate. This
  is Q8; closing it is a Phase 3 and Phase 4 entry condition.
- **T3-hosted agents use the user's provider configuration.** Allow rules
  bypass `approval-required`; plugins and connectors load; Codex writes a
  trust entry per run folder into the user's `~/.codex/config.toml`.
- **Continuation repeats work.** After a crash, T3's restart-continuation
  re-runs the interrupted work unless `continueThreadsAfterServerUpdate` is
  off (7.1).
- **Injection is cosmetic.** It hides chrome and does not stop the user from
  reaching other T3 screens. The route guard snaps back; "Wandered" is the
  fallback.
- **Tauri `unstable`.** The child web view API can change between Tauri
  versions. Ticketry pins Tauri exactly, which contains it.
- **Native view stacking.** Chat views draw above `main`. A missed overlay
  case shows a chat page drawn over a Ticketry menu. Covered by an overhaul
  case and the desktop harness.
- **Missed run end.** If the watcher misses an archive or delete, the run
  never ends and serial graph runs stall. Covered by the ordinal tracking and
  the start-up reconciliation.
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

## 13. What changed in revision 3

| Area | Revision 2 | Now |
|---|---|---|
| Gate labels | G1 Changed, G2 Passed, G3 Changed | G1 Open, G2 Changed, G3 Split, after an adversarial review of the evidence |
| Chat views | One reused view, selection counter | One view per open chat tab (the shape 0C tested), with a cap |
| Route | Page-load events and a Wandered control | A continuous route guard that snaps back; Wandered is a fallback; archive is a run end |
| Sign-in | Root, then navigate | In place at `/<env>/<thread>#token=…` whenever the view lands on `/pair` |
| Cookies | Default store, sessions revoked at start-up | Named store on macOS 14+, sessions kept, stable port |
| Keyboard | "Mechanism from Phase 0C" | T3 chords filtered in the page; Ticketry chords through the Ghostty native chord path |
| Sidecar | Generic supervision | `t3 serve`, secret stdout, stripped env, exit 78 and policy health messages, continuation setting |
| Launch | `launchThread` only | Every id and `commandId` saved first; GET-first recovery that checks the first message; two-step launch for A″ |
| Stop and cleanup | Confirmed `thread.stop` | Ticketry records the end, interrupts, confirms no active run, revokes; never archives |
| Status | Run status `waiting` | Pending `runtimeRequests`; T3-started runs; Codex to be observed |
| Run end | Stop, archive or delete from T3 | Archive or delete only; a phone stop is not an end |
| Questions | Q1–Q7 | Q1 answered; Q3 re-asked; Q8 global authority, Q9 Phase 1 start, Q10 macOS added |
