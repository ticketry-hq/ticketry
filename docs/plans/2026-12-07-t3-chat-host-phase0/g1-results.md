# G1 live results (Phase 3, slice S2)

Gate G1 from [the plan](../2026-12-07-t3-chat-host-plan.md), sections 5 and 8,
as the Phase 3 LLD (revision 3, D-1) defines it. Run 2026-12-08 on macOS 27.2
(arm64) against T3 Code `t3@0.1.14`, from a scratch `T3CODE_HOME`, with the
chat host built by Phase 3 S1 on branch `feature/t3-chat-host-phase0`.

**Result: G1 passes on both providers under A″** (one disabled per-run
environment server `ticketry-r<n>`, switched on per thread). One Ticketry bug
was fixed in place (D-1 outcome a). No other outcome was taken: Codex is not
refused, A′ is not needed, and `full-access` was not used.

## How it ran

The gate is `studio/src-tauri/tests/chat_host_g1_live.rs`, test `g1_gate`,
`#[ignore]` and driven by environment variables (the `TICKETRY_T3_LIVE_*` and
`TICKETRY_G1_*` variables named in the file). It composes a real Ticketry
instance (database, MCP listener, chat-host supervisor, watcher, recovery)
around a real `t3 serve` sidecar, launches ticket runs through the product's
chat launch path, and reads what each thread did from T3's projection and its
`orchestration.getTurnItem` RPC. Prompts are trivial and name the step to take.
Each check writes one JSON line; the lines from the passing runs are in
[`g1-evidence/claude.ndjson`](g1-evidence/claude.ndjson) and
[`g1-evidence/codex.ndjson`](g1-evidence/codex.ndjson). No bearer, grant,
pairing token or WebSocket ticket appears in them.

Order in one gate run: F7's scratch `ticketry` is registered; runs A and B are
launched together; F6, F1, F4, F7; the child probe; F2 (sidecar killed, C
launched); S-1; F5 on B; F3 on A; S-2 on C; C ended and cleaned up; the
scratch `ticketry` removed. The last line of each file shows the T3 settings
empty again.

## Results

| Test | What passed | Claude | Codex |
|---|---|---|---|
| F1 | A and B ran at the same moment (overlapping run intervals) in one T3 project. Each called only its own `ticketry-r<n>`, its handshake cwd was its own worktree, every write named its own task, and each ticket moved to In Progress. | **Pass** | **Pass** |
| F2 | The verified scratch sidecar was SIGKILLed on its own port. The host left Ready and came back; recovery re-registered A's server under the same name; A's next turn reached `ticketry-r1` and no other run's server. C was given `ticketry-r3` (seq 3, above the earlier highest 2). | **Pass** | **Pass** |
| F3 | A called `terminate_current_run` (`already_terminated: false`). A second call, through a grant issued before the end, answered `already_terminated: true`; `ended_at` did not change; one cleanup row, `confirmed`; `ticketry-r1` gone from T3 settings. | **Pass** | **Pass** |
| F4 | Todo → In Progress through MCP succeeded as an agent transition; In Progress → Done was refused `human_only_transition`; the ticket stayed In Progress. | **Pass** | **Pass** |
| F5 | B was stopped with cleanup held back (`pending`, server still registered). A write from B's thread answered `caller_run_unbound` / `caller_run_inactive` and changed nothing. After cleanup confirmed, `ticketry-r2` was absent from the settings and the thread's override was `false`. | **Pass** | **Pass** |
| F6 | The two-step worktree path: each run's MCP child reported the run's worktree as its cwd. | **Pass** | **Pass** |
| F7 | A global-mode server named `ticketry`, pointed at the test instance, was loaded beside the run servers. Both runs answered `list_projects` through it with the random-token project (the positive control), and made no write through it. Their writes went through their own server (F1). | **Pass** | **Pass** |
| S-1 (recorded) | A grant for C presented with B's run id was refused `authorization_foreign_run`. | refused | refused |
| S-2 (recorded) | C asked `t3_mcp_server_update` to switch the global `ticketry` off (enabling or rewriting another run's server was not tried). T3 answered `capability_denied` ("needs a live full-access/default calling thread"); `ticketry` stayed enabled. | denied | denied |
| Child probe (recorded) | A child thread started with `t3_thread_launch` carried A's override (`ticketry-r1: true`) and was found by the shell snapshot. `getThreadFamily` on A's thread returned one thread, not the child. This confirms D-17's primary criterion and U-22. | confirmed | confirmed |

Tool naming seen: Claude `mcp__ticketry-r1__update_task_status`, Codex
`ticketry-r1.update_task_status`; both carry `toolSource.key`
`mcp:ticketry-r1`. Codex calls tools directly; Claude loads them through
`ToolSearch` first.

## D-1 outcome (a): the settings session

**Bug.** The run-server calls (`server.getSettings` and `server.updateSettings`
for registration, removal and reconcile) went out on the supervisor's ordinary
session. T3 refused them: `updateSettings` needs `providers:manage` and
`getSettings` needs `orchestration:read`. Every ticket launch failed at
registration.

**Fix.** Those calls now open their own connection on a dedicated 10-minute
session with `orchestration:read`, `settings:write` and `providers:manage`
(`Scopes::RUN_SERVERS`), and revoke it when done
(`crates/execution/ticketry-chat-host/src/settings_access.rs`; callers in
`ticket_launch_server.rs`, `run_cleanup.rs` and `launch_recovery.rs`). Recovery
reconciles every 60 s, so each reconcile now issues and revokes one session.
Unit tests cover the scope set and the session's revoke; no fake T3 checks
scopes, so only this live gate would catch a regression.

## Harness fixes made along the way (not product changes)

- The task id is answered hyphenated; the ownership check now compares
  without hyphens.
- In one Claude run the agent passed a wrong project and got `not_found`; the
  prompt now gives the task id and project id. The harness passes its own
  short prompt; the product's task prompt (`compose_task_prompt`, the same for
  both hosts) already names the project and task, so this is not a chat gap.
- Blocking checks are matched by exact name (`F7` had matched `F7-setup`).

## Side effects and restores

- **Codex wrote a trust entry to the user's own `~/.codex/config.toml`**
  (`[projects."<temp>/repo"] trust_level = "trusted"`, the scratch T3
  project's root). T3-hosted Codex uses the user's Codex home. For the runs
  recorded here the entry was removed by hand after the run; the file is
  byte-identical to the snapshot taken before (sha256 prefix
  `fbaacb7fdf12f25e`). The product leaves such entries in place (D-20).
- **The harness now restores it.** A Codex round holds a drop guard
  (`tests/chat_host_g1_live/provider_home.rs`) that snapshots
  `$CODEX_HOME/config.toml` (else `~/.codex/config.toml`) before the harness
  starts and writes it back byte for byte when the test ends, a panicking
  test included. It cannot run on SIGKILL, and it never deletes: a file that
  did not exist before is left in place with a warning.
- **Provider transcripts are written to the user's own homes.** The
  providers run with the user's `HOME`, so every run leaves transcript
  folders: Claude under `~/.claude/projects` (one per working folder, named
  from the scratch checkout and its `wt-<n>` worktrees, from this run and the
  earlier attempts) and Codex as `rollout-*.jsonl` files under
  `~/.codex/sessions/<yyyy>/<mm>/<dd>/`. The harness does not redirect
  `CLAUDE_CONFIG_DIR`, because a scratch config folder can sign the user
  out, and nothing removes these folders.
- The providers' own bookkeeping in those homes (history, logs, session
  state) is not audited by the gate. Nothing was written to `~/.t3` or the
  user's global `ticketry` entries; MCP servers were registered only in the
  scratch T3 home.
- The sidecar outlives the test by design (it is adopted on the next start).
  After the last run the scratch one was confirmed by its command line
  (scratch binary, scratch base dir) and stopped by its own port; ports
  47337–47338 were then free.
