# CDN-4086 · Delegation on T3 0.1.14

**Shared checkout passed. Direct worktree launch is blocked.** On 2026-12-20 the pinned
host created a real app-owned child, delivered its result to the running parent and
let that parent stop a different running child. A WebSocket request with a worktree
strategy created a child that never started during the case. CDN-4087 must refuse that
choice before dispatch on this path. A successful sequence cannot indicate readiness.

## Repeat the case

From the repository root on macOS arm64 with Git and Node 22 (tested with 22.23.3),
supply the installed executable from [the pin](../../../../../config/t3-pin.json).

```sh
bash docs/plans/2026-12-07-t3-chat-host-phase0/probes/delegation/run.sh /absolute/path/to/t3
```

[run.sh](run.sh) checks the executable SHA-256 and starts a loopback server with
a fresh home, Git repository, settings, Codex executable and short-lived session.
[proof.mjs](proof.mjs) checks version, protocol 2 and migration 130. Exit zero means
the observations below reproduced, including the known worktree refusal. Revisit
the assertions when the pin changes. The first output line names the private scratch
directory. It contains `frames.ndjson` (HTTP and WebSocket), `trace` (provider
observations), `server.log` and the disposable host state. The launcher stops the
server and removes the session file. Keep the scratch directory local.

The [existing client](../t3rpc.mjs) exchanges the bearer for a WebSocket ticket,
calls `orchestration.dispatchCommand` and reads authenticated HTTP thread snapshots.
It exercises the same wire protocol as Ticketry. The parent alone receives
`thread.create` and `message.dispatch`. The probe uses the shape of
[Ticketry's ticket launch](../../../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/orchestration_commands.rs)
and the existing [identity tool](../identity-mcp.mjs). New code drives delegation,
checks both projections and controls provider timing. No product or generated contract changes.

## What the host returned

The recorded run used parent `parent-4086`, run `run:thread:parent-4086:ordinal:1`
and root `node:run:run%3Athread%3Aparent-4086%3Aordinal%3A1:root`.
The direct request used the active run and root, `delegated_task.request`,
`completionWake: "always"` and command ID `act:/% #東京`. The wire reply was
`{"sequence":30}`. Replaying while active and after completion returned 30 each
time. There was one child, one user message and one provider turn for that command.

| Observation | Evidence from this run |
| --- | --- |
| Parent record | `origin=app_owned`, matching thread, run and root, ID `node:delegated-task:act%3A%2F%25%20%23%E6%9D%B1%E4%BA%AC` |
| Actual child | `thread:delegated-task:act%3A%2F%25%20%23%E6%9D%B1%E4%BA%AC`, lineage parent `parent-4086`, relationship `subagent`, forked from that task node |
| First message | `message:delegated-task:` plus the same encoded suffix. Sender was the parent. The `subagent_spawn` transfer targeted the run holding that message. Use that run for the initial delegation even if later turns exist. |
| Unobserved reply | A second request with identical text and a different ID had its reply discarded by the caller. Replaying on another socket returned the recorded sequence 50 and started no second provider turn for it. |
| Cancellation | The parent used its injected T3 MCP session to call `task_cancel` on the second task ID. T3 returned `cancel_requested`. Only that provider received `turn/interrupt`. Its run became `interrupted` and delivery `disposed`. Parent and first child remained running. |
| Completion | T3 projected the first task as `completed`, result `CHILD_RESULT_4086`, delivery `delivered`. A single parent message and a provider `turn/steer` carried the task, child and result. No `task_status` read consumed it. |
| Invalid context | T3 refused a real child root as unrelated to the parent run. With the provider interrupt held open, T3 said the parent was stopping. After release, T3 said it was inactive. No extra task appeared. |

[The correlation checks](evidence.mjs) use the pin's `encodeURIComponent` mapping
only as a candidate. Encode the complete thread ID again as a single HTTP path
segment. Interpolating the raw ID as in the current Rust snapshot readers returned
404 `thread_not_found` for this child. The encoded path returned 200. A sequence
has no thread identity. Reusing a real pre-dispatch snapshot and withholding a
child snapshot simulated delayed reads. A missing task, null child ID or missing
snapshot stayed pending. A substituted fork node failed verification. These are
controlled inputs, not measurements of natural projection lag or packet loss.

## Authority and workspace limits

- The WebSocket handler applies `withCreationProvenance`. Sending `createdBy: "agent"`
  produced `user` on the task, child and prompt. The provider received the supplied
  text verbatim. Ticketry must record the authenticated initiator, identify the
  agent in the brief and check the grant, environment, active root, provider,
  modes and checkout itself. Text conveys attribution only. The probe rejects a
  mismatched environment locally against the actual host descriptor. There is
  no environment field in the command.
- The fixture allows the parent's exact selection. T3's own parent MCP session
  refused a broader child mode with `runtime_mode_escalation_denied`. The
  WebSocket path cannot stand in for the agent session's authorization checks.
  Observed Codex `gpt-5.4`, `auto`, `default`, provider `workspaceWrite`,
  `on-request`, `auto_review` and the parent cwd on the shared child.
- Both running checkout types got the same otherwise disabled `ticketry-r1`
  stdio configuration, including the parent's sentinel authorization value.
  The fixture invoked `whoami` in each configured cwd. Only that server and the
  two T3 servers were configured. This association grants no independent identity.
  The inherited credential alone cannot distinguish child from parent. Keep
  the grant and handshake parent-owned. Never use parent termination to stop a child.
- With `{type:"worktree",baseRef:"main",startFromOrigin:false}` the WS run remained
  `preparing`, with null path and no provider start. `prepared-run.retry` returned
  “has no workspace preparation to retry.” The parent MCP control used
  `delegate_task` with `isolation:"worktree"`. T3 created a registered Git worktree
  at the parent's HEAD and started the provider there with agent provenance and
  automatic sender attribution. In the pinned executable, `OrchestratorMcpService.delegateTask`
  additionally calls `threadLaunch.prepareRun` after dispatch. The WS handler
  omits that step. Both tasks were cancelled through the parent.

T3 handled authentication, orchestration, Git preparation, cancellation and delivery.
[The scripted Codex app-server](codex.cjs) supplied turn events, the answer and
the parent's tool calls. It lacks branch-name generation, so T3 kept its generated
branch name. The run server used an inert identity tool. CDN-4087 reuses the script in its
live gate (`studio/scripts/subtask-delegation-live.sh`), where a `.tool` file with
`ticketry: true` calls the run server T3 configured. This case makes no claim
about paid models, production Ticketry grant enforcement, native Chat rendering,
the future subtask binding or recovery after a restart.
