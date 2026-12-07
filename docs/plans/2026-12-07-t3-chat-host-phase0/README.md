# Phase 0 evidence: T3 chat host

Evidence for [the plan](../2026-12-07-t3-chat-host-plan.md), section 5.
Gathered 2026-12-07 on macOS 27.2.1 (arm64), against T3 Code `t3@0.1.14`
run from a scratch `T3CODE_HOME`. Nothing in this folder is product code.

Status: **0A and 0B done. 0C not started** (see the end of this file).

## What is in this folder

| Path | What it is |
|---|---|
| `frames/*.ndjson` | Every HTTP and WebSocket frame the probe client sent and received, one JSON object per line, in order. Bearer tokens, WebSocket tickets and sign-in tokens are replaced by `<bearer>`, `<ws-ticket>` and `<redacted>`. Probe credentials are fake labels (`cred-run-A-0001`) or `<redacted>`. |
| `snapshots/*.json` | Thread snapshots (`GET /api/orchestration/threads/:id`) saved at the moments the status table below describes. |
| `probes/` | The throwaway scripts: `t3rpc.mjs` (HTTP and WebSocket client), `launch.mjs`, `g2-launch.mjs`, `dispatch*.mjs`, `status.mjs`, `settings.mjs`, `identity-mcp.mjs` (the identity probe MCP server), and `t3w.sh` (the guard that refuses to run `t3` without the scratch home). They read the bearer token from a scratch file that is not committed. |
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

## 0C — not started

0C needs a cold `bun install` and a debug Tauri build in this worktree. The
disk had 12 GiB free when 0A/0B finished, which is not enough headroom to risk.
It also needs a person at the machine for parts of steps 11 to 14. Inputs
are ready:

- `source-reports/read_ticketry-desktop-harness.md`: what `unstable` changes,
  why a second web view breaks every Ticketry command that takes a
  `WebviewWindow`, the capability change, a throwaway patch sketch, and why
  the WebDriver harness cannot see a child web view.
- `source-reports/read_web-chrome.md`: the sidebar and header selectors
  (`[data-chat-header]` exists), the localStorage key, every way out of a
  thread, and a draft selector file.
