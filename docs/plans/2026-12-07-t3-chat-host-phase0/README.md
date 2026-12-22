# Phase 0 evidence: T3 chat host

Evidence for [the plan](../2026-12-07-t3-chat-host-plan.md), section 5.
Gathered 2026-12-07 on macOS 27.2.1 (arm64), against T3 Code `t3@0.1.14`
run from a scratch `T3CODE_HOME`. Nothing in this folder is product code.

Status: **0A, 0B and 0C run; an adversarial review then corrected the labels.**
0C ran on macOS 27 only, in a standalone Tauri spike. Gate labels after the review:

| Gate | Label | In one line |
|---|---|---|
| G1 | **Open** | A per-run credential is *delivered* (A′, A″). Authentication is not shown: cross-run refusal, revocation, idempotent terminate and the global-authority exposure are untested. |
| G2 | **Changed** | Launch dedupe holds by `commandId`, also across a graceful sidecar restart and on the `thread.create` path A″ needs. It forces Phase 2 changes (T3-started runs, persisted `commandId`s, two-step launch for A″). A SIGKILL of T3 between accept and resend is untested. |
| G3 | **Split** | **Changed** for chat web views on macOS 27.2.1. **Open** for overlays, the Ghostty tab, the route guard, the reused-view selection race, mid-switch sampling and macOS 11–26. |

The review's findings are folded into each section below; the extra probes it
prompted are in "Post-review checks" at the end.

## What is in this folder

| Path | What it is |
|---|---|
| `frames/*.ndjson` | Every HTTP and WebSocket frame the probe client sent and received, one JSON object per line, in order. Bearer tokens, WebSocket tickets and sign-in tokens are replaced by `<bearer>`, `<ws-ticket>` and `<redacted>`. Probe credentials are fake labels (`cred-run-A-0001`) or `<redacted>`. |
| `snapshots/*.json` | Thread snapshots (`GET /api/orchestration/threads/:id`) saved at the moments the status table below describes. |
| `probes/` | The throwaway scripts: `t3rpc.mjs` (HTTP and WebSocket client), `launch.mjs`, `g2-launch.mjs`, `g2c-create.mjs` (post-review dedupe and restart checks), `retitle.mjs` (CDN-3649 rename), `dispatch*.mjs`, `status.mjs`, `settings.mjs`, `identity-mcp.mjs` (the identity probe MCP server), and `t3w.sh` (the guard that refuses to run `t3` without the scratch home). They read the bearer token from a scratch file that is not committed. |
| `identity/` | Every record the identity probe wrote (0B and G1): one JSON file per MCP child start (`<label>-<pid>.json`) and per tool call (`-call.json`). They hold `T3CODE_*` variable *names* (values only for thread, project, run and environment ids), the canonical cwd, parent commands, and a sha256 prefix (`credentialSha8`) of the planted credential, never the credential. `round1`–`round3` are candidate A, the top level is A′ and folder checks, `round4` is A″ (`X1.sha8`/`X2.sha8` are the prefixes planted for r1 and r2). |
| `spike0c/` | The 0C standalone Tauri app (Ticketry's pinned Tauri versions, `unstable`), its per-run JSON reports and two screenshots. See "0C" below. |
| `chrome/` | The chat chrome CSS and document-start init script, tagged `t3-0.1.14` (step 13's output). |
| `source-reports/` | Source readings of T3 at the release and of Ticketry at this branch, each followed by an adversarial re-check (`verify_*`). Cited below by file name. |

The frame files map to steps as follows: `smoke` (0A.4 first contact),
`g2` and `g2-kill` (G2), `status` (0A.5), `stop` (stop, archive, delete),
`kill` (0A.6), `0b` and `0b-folder` (0B.7 to 0B.9), `g1b` (G1 candidate A″),
`g2c` (post-review `thread.create` dedupe and restart dedupe), `retitle`
(CDN-3649, 2026-12-09: one `thread.metadata.update` accepted at line 9–10
with the shell thread list showing the new title at line 12; a rename of an
unknown thread is a `Fail` at line 14 and the misspelled `thread.meta.update`
a `Die` at line 16; probe `probes/retitle.mjs`, run with a copy of
`t3rpc.mjs` against a scratch home. A thread snapshot read by hand afterwards,
not recorded in the file, showed `titleRenamed: true`).

`settle` records CDN-3657's settle and unsettle calls against the pinned
sidecar, including the parent settling while a side chat is still active.
See [the results and reproduction steps](settle-results.md).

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

### 4. Launch by protocol — **G2 changed**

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
| Kill the client after sending, before reading any frame (T3 kept running) | The thread launched and completed. Resending the identical request adopted it (`resumed:true`). A GET by id was not part of this test. (`frames/g2-kill.ndjson`) |
| Same `threadId`, new `commandId` | Refused: `OrchestratorThreadAlreadyExistsError`, `threadIdTaken:true`. No second prompt. |
| `message.dispatch` resent with the same `commandId` | Same sequence (658 twice). "No second message" rests on that and on source (`replayCommandReceipt`); no snapshot was taken after the pair. (`frames/stop.ndjson:91-94`) |
| `message.dispatch` with the same `messageId` but a new `commandId` | **A second run was created**, and the one message row was re-bound to the second run, so the first run's prompt record is gone. `messageId` does not deduplicate. (`frames/stop.ndjson:69-76`, `snapshots/two-th-two.json`) |
| **Post-review:** graceful sidecar restart (SIGTERM, restart), then the G2 launch resent | `resumed:true`, sequence 10. Still one run, one user message. (`frames/g2c.ndjson`) |

Why it works, from source: `ThreadLaunchService.launch` is uninterruptible, a
new thread's claim carries its first message, and command receipts are stored
durably by `commandId`.

**Dedupe is by `commandId` (plus `threadId`), not by payload.** A resend with
the same `commandId` and a different title returned the original sequence and
left the title unchanged (post-review, `thread.create`). A command rejected
once stays rejected for that `commandId`
(`OrchestratorCommandPreviouslyRejectedError`, source only), so a retry after
a rejection needs a new `commandId` and a new `threadId`. Ticketry must persist
every `commandId` before it sends and reuse it on retry.

**Why Changed, not Passed.** The narrow launch-dedupe result holds, but the
gate's findings change Phase 2: T3 starts runs by itself after a crash
(section 6); every send, not only the launch, needs a persisted `commandId`;
and A″ (section 8) cannot use `launchThread`, which has no `toolOverrides`
field, so it launches in two steps (`thread.create`, then `message.dispatch`).
**Still untested:** T3 SIGKILLed between accepting a launch and the resend
(source says receipts survive), any Codex launch under G2, and recovery by
GET first when the provider was disabled after the crash (launch checks the
provider before it replays the receipt, `ThreadLaunchService.ts:1520-1525`).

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

- **Claude only.** Every status launch used a Claude model. Codex statuses
  and request kinds were observed afterwards, before the Phase 2 LLD; see
  [Codex statuses](#codex-statuses-2026-12-07). "Completed" and "Failed" are shown in `frames/status.ndjson`, not in a
  snapshot file.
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

- From the server log (not in this folder): the orphaned agent processes
  exited within about 5 seconds through T3's watchdog, and restart recovery
  logged `terminalizedRuns:1`, `stoppedSessions:5`.
- Run 1 became `cancelled`. **T3 then added run 2 by itself**
  (`restartContinuationOfRunId` set), with a T3-authored user message
  ("Continue where you left off…"), and ran it. The agent said it was
  "Running it again": continuation repeats work, and this test ran in
  `full-access` mode, so a repeat under `approval-required` is untested.
- A follow-up message was accepted and queued behind it (`queuePosition:1`).
  It was not observed to complete: the last frame shows run 2 `running` and
  run 3 `queued`.
- **This is a setting, not fixed behaviour.** The continuation runs only when
  `continueThreadsAfterServerUpdate` is true for the thread's project
  (default true, overridable per project; T3
  `packages/contracts/src/settings.ts:1461-1463`). Ticketry either turns it off
  in the sidecar's settings, or its watcher maps T3-started runs into the same
  Ticketry run. Either way the watcher must expect runs it did not start.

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
- **Codex** runs one shared app-server for every thread, across projects.
  **`T3CODE_THREAD_ID` under Codex is inconsistent; never rely on it.** T3
  adds it to a stdio server's env only when the server's name matches a stdio
  server in Codex's effective config (`config/read`). In `identity/` it was
  present in 4 of 6 records for project entries named `ticketry`
  (round1 `projB-62237`, round2 `projA2-63079`, round3 `projA2-63905`,
  `projB-66818`) and absent in 2 (`round1/projA-62205`, `run0001-64783`). It
  was absent in all 5 records for other names (every `env-wide` Codex child,
  and `ticketry-r2`). That a user-config server gets it is source only.
- **T3-hosted agents load the user's own configuration.** Claude's session
  had the user's global `ticketry` and `ticketry-pocock` entries, a plugin
  server and claude.ai connectors (it named three). Both `ticketry` entries
  **failed to connect**, because Ticketry was not running: Claude said so
  (`snapshots/id-id-claud.json`), and Codex logged "MCP server ticketry failed
  to start". So the entries are configured and a connection is attempted;
  reaching them with Ticketry running is expected but untested.
- **T3's own MCP server is exposed to agents.** Both providers listed
  `t3-code` / `t3_code`. Its tools include `t3_mcp_server_update` (changes
  environment or project MCP servers; needs only `full-access` mode) and worker
  and thread launches, whose threads inherit the caller's `toolOverrides`
  (T3 `toolkits/project/handlers.ts:495-497`). Not tested: whether an agent can
  switch on or rewrite another run's server this way.
- A project-level server named `ticketry` replaced the user's global
  `ticketry` for threads in that project (the call reached the probe). This was
  seen only while the global server was down, so it cannot tell shadowing from
  fallback.
- `ps -E` on macOS 27 does not show another process's environment, so a
  credential in an MCP child's env is not readable by other users' processes.

### 8. Per-run credential — **G1 open** (delivery shown, authentication not)

| Candidate | Result |
|---|---|
| **A** — one project-level `ticketry` entry, rewritten before each launch | **Fails.** Two concurrent threads in two projects each got their own credential, on both providers. After rewriting A→A2, new threads got A2 and old idle threads kept A through their still-live MCP child. **After a sidecar restart, the old threads got A2** — the newer run's credential — on both providers (`identity/round3`: `g1-cl-A` and `g1-cx-A` carry `ab444842`, A2's prefix). The restart is not in a committed frame; the evidence is the new parent pids (Claude 62399→64009, Codex app-server 61326→63883). T3 re-reads settings at every session prepare (`ProviderSessionManager.ts:804-806`), so a finished run's thread, resumed from the phone, acts as the newer run. |
| **A′** — one T3 project per Ticketry run: a non-git per-run folder registered with `--track <worktree>`, threads launched with `existing_worktree` into the real worktree, the credential `sensitive` in that project's `ticketry` entry | **Delivery passes** on both providers (`identity/run0001-*`): each thread received the run's credential, and the real cwd equals the worktree (`pwd -P` and a written file). Only one per-run project existed, so isolation between two A′ runs was not tested; isolation is shown across two projects that share one worktree, and for Codex it rests on round 1 (candidate A's setup). The `--track` registration and the duplicate-path refusal were CLI calls whose output is not recorded. Cost: the phone lists one T3 project per run. |
| **A″** — one disabled environment server per run (`ticketry-r<n>`, credential `sensitive`), switched on for that run's thread only by `thread.create {toolOverrides:{mcpServers:{"ticketry-r<n>":true}}}` | **Delivery passes on both providers; isolation is partly shown** (`frames/g1b.ndjson` for the commands, `identity/round4` and the top level for outcomes). Claude thread `g1c-cl-r1` got `f280fb05` (r1's planted prefix, `round4/X1.sha8`). The Codex record `round4/r2-66817` got `a93865a0` (r2's prefix); it has no thread id, so it is tied to `g1c-cx-r2` by elimination. The Claude control thread `g1c-cl-ctl` started no r1 or r2 server. After `ticketry-r1` was removed from settings and the session idled out, the reopened r1 thread (11:02:40) started `env-wide` and `projB` children but no r1 child. That the old r1 child process exited is not recorded. **Codex-to-Codex isolation is untested** (one Codex thread only, and Codex shares one app-server). Every g1c thread also had project B's `ticketry` entry (`217c8f3c`). Cost: tool names become `mcp__ticketry-r<n>__…`, and launch takes two commands (below). Gain: no extra T3 project per run. |
| **B** — credential in the transcript | Not tested. Weaker than assumed: under Codex a T3-defined bridge gets no reliable thread id. |

Facts every candidate must live with:

- **A″ needs a two-step launch.** `launchThread`'s input has no `toolOverrides`
  (T3 `packages/contracts/src/orchestrationV2.ts:4369-4389`), so A″ launches
  with `thread.create` (with `toolOverrides`, `branch`, `worktreePath`) and
  then `message.dispatch`. The post-review checks showed `thread.create`
  dedupes by `commandId` and records the folder fields as given. A crash
  between the two leaves a thread with no first prompt, so recovery must check
  for the first message, not only the thread.
- **Revocation in T3 is limited, so Ticketry revokes on its side.**
  `thread.tool-overrides.set` is refused while the thread has unfinished work.
  On an idle thread, a changed override (or `thread.archive` / `thread.settle`)
  detaches the session at once ("Tools changed."). Removing a server from
  settings reaches the thread only at its next session prepare: 2 minutes idle
  for resumable providers when no background work pins the session (pinned work
  can hold it up to 4 hours), or a restart. **Ticketry must invalidate the
  credential itself when the run ends.** T3 settings are only hygiene.
- **The credential is run-wide, not thread-wide.** Threads an agent creates
  through T3's own `t3-code` MCP inherit its `toolOverrides`, so they hold the
  run's server too. Ticketry revokes at run end whatever T3 threads exist, and
  Phase 3's replacement must account for T3 child threads.
- **Per-run server names are never reused.** A″ never rewrites a credential,
  so A's restart failure applies only if a `ticketry-r<n>` name comes back for a
  later run. A″ across a sidecar restart is untested.
- **The user's global `ticketry` server is configured for T3-hosted agents**
  (section 7). Under A″ the per-run server has a different name, so the global
  entry would sit beside it (inferred: in the A″ round, project B's `ticketry`
  entry hid it). **Neither proposed mitigation closes the exposure.** Ticketry's
  global mode accepts a bare `{"ticketry_mcp_auth":1,"mode":"global"}`
  handshake with no secret; the listener cannot see `T3CODE_THREAD_ID` (and
  under Codex it is unreliable), and a full-access agent can open
  `<data-dir>/mcp.sock` itself. Separate provider homes (`homePath`) remove the
  config entry, not the socket. A boundary needs global mode to require a
  credential, or the socket to be unreachable from sidecar agents (separate OS
  user or sandbox). That choice is part of G1's pass condition.
- **A Claude MCP registration failure does not stop the session**
  (`ClaudeAdapterV2.ts:2030-2046`). Ticketry must check the server is present
  before relying on it, for example by waiting for the first authenticated
  handshake.

**Verdict: open.** Stock T3 can *deliver* an individual per-run credential
(A′ and A″). Step 8's pass test is not met. Still to test, against Ticketry:

- for each provider, two threads at once in one project, each acting on its
  own run (Codex-to-Codex under A″ in particular);
- refusal when one run claims another's id, including through the `t3-code`
  tools;
- loss of write authority at run end through Ticketry-side revocation, with
  the thread resumed afterwards;
- `terminate_current_run` idempotency;
- A″ across a sidecar restart;
- the global-authority decision above, tested with Ticketry's global server up
  on both providers.

A″ stays the working candidate. G1 blocks Phase 3, not Phases 1 and 2.

### 9. The agent's real folder — passed, with one strategy ruled out

(`frames/0b-folder.ndjson`, `snapshots/pwd-f-run-cx.json`)

| Strategy | Agent's canonical cwd |
|---|---|
| `{type:"root"}` | The project root |
| `{type:"existing_worktree", worktreePath}` | Exactly that worktree. `thread.worktreePath` matches. No branch rename runs when `branch` is omitted. |
| `{type:"worktree", baseRef}` | A folder T3 chooses (`<home>/worktrees/<repo>/t3-<hash>`) on a branch named from the prompt (`t3/call-ticketry-whoami`). **Must not be used.** |

For Codex, `providerSessions[].cwd` reports the shared app-server's cwd, not
the thread's. Use `thread.worktreePath`.

**A″'s path (post-review, partly).** `thread.create` with `branch` and
`worktreePath` records exactly those values in `projection.thread`
(`frames/g2c.ndjson`). No agent turn ran on that thread, so the agent's real
cwd on this path is still to be checked in Phase 2. The managed `worktree`
strategy was tried on Claude only, and the "existing worktree" was a scratch
worktree Ticketry had not indexed.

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

No report records the `SPIKE_STORE` or `SPIKE_KEYFILTER` switches or the OS
version; each run's switches are known from its run name.

### 10. Development build — not run as written

Step 10 asked for `bun run desktop:dev`. The spike stands in for it. The
`WebviewWindow` command breakage under `unstable`, and the change to how the
main web view is composed, are from source reading only. Ticketry has about
40 `WebviewWindow` uses under `studio/src-tauri`; Phase 1 meets them.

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
- **The cookie survives a restart** in the default store (r2, r3, r4,
  r7–r9 needed no token). That it also survives in a named store (r6) rests on
  the run name: no report records which store was used, and r6 cannot be told
  apart from a default-store restart.
- **A named store starts empty.** It showed `/pair` even though the default
  store was signed in (r5). Ticketry can therefore keep T3's session out of
  its own page's store, on macOS 14 and later.
- **Older macOS: not tested.**
- **Development caveat (source only).** Ticketry's development main page is
  `http://127.0.0.1:5174`, the same host as T3. Cookies are not port-scoped,
  so in development the default store shares `127.0.0.1` cookies between
  Ticketry's page and T3. That is a further reason to give chat views a named
  store.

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
  `studio/src-tauri/build.rs:15-55`). The spike's main page is
  `tauri://localhost`; with Ticketry's development page on
  `http://127.0.0.1:5174`, T3's `http://127.0.0.1:47313` stays "remote" only
  because Tauri's local-URL check compares the port (source only). Phase 1
  tests IPC refusal with the main page on the development URL.
- A stand-in command (`spike_secret`) was called, not a Ticketry command.

### 13. Chrome — CSS passed, one more panel hidden; key filter partly shown

- **The planned chrome is hidden.** The planned CSS hides the header, the
  left sidebar and its control (the probe reports them hidden). The gap was not
  queried; it is inferred from the chat column filling the view
  (`1100x720`). The probe's `visible`/`hidden` describes CSS layout, not what
  is on screen. The sidebar-collapse key took effect: `data-sidebar-state`
  reads `collapsed` (r3 `a_afterSignIn`); the key's read-back proves nothing,
  since the init script writes it.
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
    refused and the page stayed put.
  - **`window.open` returned `null` because no new-window handler is
    installed**, not because the policy refused it: `on_navigation` never saw
    the popup URL. Phase 1 adds a new-window handler that opens http(s) links
    in the system browser, with a test.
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
  - **A key filter can swallow T3's chords.** In r9 a capture-phase
    `keydown` filter (the spike's: `e.key`, Cmd or Ctrl) ran before T3's
    listeners. Without it, ⌘N opened the "new thread in" palette; with it, ⌘N
    opened nothing. ⌘K has no clean control: unfiltered, it left no dialog
    (probably closing the ⌘N palette), so only the filter's own counter
    (`blocked:2`) shows ⌘K was caught. The events were synthetic and sent to
    `window`, so listeners on `document` or the composer never saw them.
  - **The committed filter has not run in a web view.** It matches Cmd only
    (Ctrl+N/P/B/K/O are text-editing keys in the composer), takes the letter
    from `e.key`, and falls back to `e.code` only when `e.key` is not a Latin
    letter (Option, non-Latin layouts). An `e.code`-only match would miss
    ⌘K on Dvorak. Its logic was checked in Node (post-review checks).
  - **Deliberately not blocked**, left to the route guard: mod+shift+t
    (reopen closed), mod+z (thread undo, which can undo an archive),
    mod+alt+enter (send and new thread), mod+j (T3 terminal), and
    mod+shift+x / g / l (workspace, branch, previous worktree). **Known cost:**
    blocking mod+b also blocks composer bold.
  - **Cmd+number thread jumps** stay inactive while `window.desktopBridge`
    is undefined (`desktopBridge: "undefined"` in every probe).

### 14. Two chats — settled end states pass; overlays, Ghostty and mid-switch open

- **Fast switching, end states only.** 40 hide/show/`set_focus` cycles ran
  at 40 ms (1.7 s in total). Nothing was sampled during the loop. After an
  800 ms settle, in two end states (ending on A, then on B), the last-shown
  chat was the only unhidden *chat* view (`main` is always unhidden), and
  AppKit's first responder was its `WryWebView`. `document.hasFocus()` was
  true only there, and the hidden chat reported `visibilityState: "hidden"`.
  Which thread is visible *throughout* a switch is not shown.
- **Focus back to Ticketry.** `set_focus` on the main web view moved the
  first responder to `main` while chat B stayed visible above it.
- **A hidden view is not unhidden by its own page load.** B was hidden, then
  navigated, and nothing showed it again (r7 `hiddenNav_*`):
  - B stayed `hidden`, sampled every 500 ms for 5 s;
  - A kept the first responder;
  - B's page loaded with `visibilityState: "hidden"`.

  This cannot fail the way the gate cares about. The gate's case is a load
  that finishes after the user selected another chat, where Ticketry's own
  show logic could expose it. In the plan's single reused view (one view,
  a selection counter) that race was not exercised.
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
    checked instead);
  - the single reused view's selection race, and per-cycle sampling.

### 15. Browser fallback — partly covered

- **Standing in for a fresh browser profile:** the named store in r5
  started empty and followed `/<env>/<thread>#token=…` straight to the
  thread.
- **Not tested:** a real browser (Safari or Chrome). Playwright and its
  browsers are not installed here, and the disk left was too small to add
  them. The code path is the same web client, but this stays a Phase 1 check.

### G3 verdict

**Split.**

- **Changed, for chat web views on macOS 27.2.1.** Sign-in in place, the
  shared cookie, restart, IPC refusal in Ticketry's capability shape, chrome,
  two settled switching end states, and focus back to `main`. Two findings
  change Phase 1's design: Ticketry must guard the route itself
  (`on_navigation` cannot see in-app route changes), and the visible chat must
  be hidden while an overlay is open (chat views draw above `main`).
- **Open** for:
  - Ticketry overlays and focus restore after one closes;
  - switching to and from the Ghostty tab;
  - the route guard (neither option was tried);
  - the single reused view's selection race, and visibility sampled during a
    switch;
  - the committed key filter, with real key presses;
  - the `WebviewWindow` command breakage under `unstable` (source only);
  - macOS 11–26 (by the user's decision, G3 is judged on macOS 27 only; older
    versions are untested, and section 6 of the plan must not claim them).

Plan section 3 says the gated phase does not start until its gate passes.
**Whether Phase 1 may start with the Open parts as its first exit tests is
the user's decision** and has not been made.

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

## Post-review checks (2026-12-07)

An adversarial review of 0A–0C (three gate refuters and a completeness critic)
produced the corrections folded in above. These cheap gaps were then closed
with protocol-only probes against the scratch sidecar (no model turns), using
`probes/g2c-create.mjs`; frames in `frames/g2c.ndjson`.

| Check | Result |
|---|---|
| `thread.create` (project B, `branch: ticket/PROBE-1`, `worktreePath: <scratch>/wt-ticket`, `toolOverrides {ticketry-r2: true}`) | Sequence 1907. The snapshot records exactly that branch, worktree and override; no runs, no messages. |
| Same `commandId` resent | Sequence 1907 again. |
| Same `commandId`, different title | Sequence 1907; the title stays "g2c create 1". Dedupe ignores the payload. |
| New `commandId`, same `threadId` | Refused: "Thread g2c-create-1 already exists. Use a new thread id." |
| Graceful sidecar stop (SIGTERM, stopped in about 1 s) and restart, then the create resent | Sequence 1907; snapshot unchanged. |
| The original G2 `launchThread` resent after that restart | `resumed:true`, sequence 10. Before and after: one completed run, one user message, no new run. |
| The committed init key filter, run in Node against 13 synthetic events | All pass: ⌘K/⌘N blocked; plain ⌘F, ⌘C, ⌘V free; ⇧⌘F blocked; Dvorak ⌘K (`e.key` "k", `KeyV`) blocked; Dvorak ⌘X (`KeyB`) free; Option-⌘K and Cyrillic ⌘K blocked via `e.code`; brackets blocked; Ctrl+K free. Not a web-view test. |

Not closed by these checks: a SIGKILL of T3 between accept and resend, any
Codex launch under G2, and an agent turn on a `thread.create` thread (its real
cwd, and the crash between `thread.create` and `message.dispatch`).

## Codex statuses (2026-12-07)

Observed on the scratch sidecar (t3@0.1.14, model `gpt-6-luna`) as Phase 2's
precondition. Each round is one thread; the projection is
`GET /api/orchestration/threads/<id>`, and the shell row is
`GET /api/orchestration/shell` (`snapshots/codex-shell-after.json`).

| Round | Projection | Shell row (`ThreadShell`) | File |
|---|---|---|---|
| Approval (`approval-required`, shell write) | run `running`; `runtimeRequests[]` `kind:"command"`, `status:"pending"`, `responseCapability.type:"live"` | `status:"running"`, `pendingRuntimeRequest {id, kind:"command", createdAt, blocking:true}` | `codex-approval-before.json` |
| Approval answered `decision:"accept"` | request `resolved`; run `completed`; the command ran | `status:"completed"`, `pendingRuntimeRequest:null` | `codex-approval-after.json` |
| Question (`interactionMode:"plan"`) | run `running`; request `kind:"user_input"`, `pending`; turn item `questions[0] {id:"greeting", header, question, options}` | `running` with a pending request | `codex-question-before.json` |
| Question answered `answers:{"greeting":"Hello"}` | request `resolved`; run `completed` | `completed` | `codex-question-after.json` |
| `run.interrupt` mid-command | run `interrupted`; provider thread `idle` | `status:"interrupted"` | `codex-interrupted.json` |
| Unknown model | run `failed` | `status:"failed"`, `lastErrorClass:"provider_error"` | `codex-failed.json` |
| SIGTERM to the sidecar with an approval pending, then restart | run `cancelled`; request `cancelled`, `responseCapability {type:"not_resumable"}`; session `stopped`; no continuation run | `status:"cancelled"`, `pendingRuntimeRequest:null` | `codex-stop-pending.json`, `codex-stop-after-restart.json` |

- **Same shape as Claude.** Run statuses, request lifecycle and the graceful
  stop match the Claude table above. `waiting` was not observed for either
  provider: "Needs you" comes from a pending request, and the shell row
  already carries it as `pendingRuntimeRequest`.
- **Answers are keyed by question `id`.** Codex's question carries
  `id:"greeting"`, and the answer map used that id. Phase 2 keys answers by
  the question's `id` when present, else by its text.
- **Codex request kind is `command`** for a shell command, where Claude's
  file write was `file-change`.
- **Codex follows the user's own instructions.** Of five shell-write
  prompts, one was declined because the user's global agent instructions asked
  for a terminal pane first, and one because the path was outside the writable
  workspace; three raised the approval. Prompts in tests must not depend on Codex choosing to act.
- **`thread.tool-overrides.set` was accepted mid-run.** `{"probe":false}`
  returned `Success` while an approval was pending, and the run continued.
  `probe` is not a configured server, so this may be a no-op the refusal
  check skips; the refusal reported in `source-reports/verify_mcp-env-identity.md`
  was not reproduced. On an idle thread it is accepted and the shell row shows
  `toolOverrides:{}`.
- **Side effect on the user's Codex config.** T3's Codex session added
  `[projects."<scratch repo>"] trust_level = "trusted"` to `~/.codex/config.toml`.
  It was removed and the file matches its pre-round snapshot. A packaged
  sidecar would do the same for each project it opens; Phase 2 records this
  as a host side effect.
- **Ping/Pong** was not exercised: the probes never send `Ping`, and the
  server's Pong keeps the socket alive (see `source-reports/read_wire-protocol.md`).

