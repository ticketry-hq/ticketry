# Settle and unsettle in T3 Code 0.1.14

CDN-3657 used the release executable whose SHA-256 matches `config/t3-pin.json`
(`1c3445454ddaf458d98e83e91188b51f619456b0103ed6ed8c01b99f193309f5`). The
sidecar listened on loopback with a disposable T3 home, Git repository and
bearer session. The [probe](probes/settle.mjs) wrote the [recording](frames/settle.ndjson)
with its bearer token and WebSocket ticket redacted.

**Ticketry will interrupt the side chat and settle both threads.** T3 accepted `thread.settle`
on an idle parent while the parent's side chat had a turn starting. After
the command, the parent was settled and the side chat still had an active
run. The shell response still contained both threads and identified the
child as a side chat of that parent. Sidebar rendering and the behavior of
other child types were outside this capture. Ticketry's planned busy-thread
retry cannot make it wait for this child because T3 accepted the settle.

| Question | Evidence | Result |
| --- | --- | --- |
| P1 | Recording, lines 17–22 | The first read showed `settledOverride: "settled"`, `settledAt` set, `unsettledAt: null` and `archivedAt: null`. |
| P2 | Recording, lines 35–40 | The first read showed `settledOverride: "active"`, `settledAt: null` and `unsettledAt` set. |
| P3 | Recording, lines 8–16 | Unsettle succeeded on a thread that had never been settled. |
| P4 | Recording, lines 44–52 and 62–76 | A running turn, a held user message and an archived thread each returned a structured `Fail` with `_tag: "OrchestrationV2DispatchCommandError"` and a distinct detail. Archived unsettle returned the same error type. The separate [approval capture](frames/settle-approval.ndjson#L14) shows the pending command approval, the structured refusal, and the unchanged projection on lines 14–19. |
| P5 | Recording, lines 17–28 | Replaying the accepted settle with the same command ID returned the original sequence and left `settledAt` unchanged. |
| P6 | Recording, lines 71–79 | `expectedLatestRunId` pointing to the older run was refused after a newer run was queued. The detail was `The thread received another run before settlement.` |
| P7 | Recording, lines 29–34, 53–61 and 95–103 | A message cleared settlement. Retitling preserved it. Interrupting a previously interrupted run on a settled thread was refused as `not interruptible`, and settlement persisted. |
| P8 | Recording, lines 80–88 | Directly invoking `thread.auto-settle` produced the same settlement fields as a manual settle. The scheduled trigger itself was outside the capture. |
| P9 | Recording, lines 19–22 and 37–40 | Both changes appeared on the first read. Each read reply was logged 14 ms after the corresponding WebSocket reply in this capture. This bounds the observation for these two requests only. |
| P10 | Recording, lines 107–127 | Parent settlement succeeded while a side chat's turn was starting. Afterward the child was still unsettled and remained active in the shell response. |

After the probe declined the fixture's approval and observed the run complete,
replaying the refused settle command returned a previously rejected error.
A fresh command ID on the same thread succeeded and the next read showed
`settledAt` set. See the [approval capture](frames/settle-approval.ndjson#L20),
lines 20–33.

The original recording surfaced the P10 discrepancy and the user chose to
interrupt the side chat before settling it and its parent. The approval
recording covers P4 and the retry behavior.

## Reproduce the capture

1. Verify the pinned executable against `config/t3-pin.json`. Create a
   scratch directory with `home`, `repo`, `probes` and `secret` subdirectories.
   Initialize `repo` with a first commit on `main`. Copy `settle.mjs` and
   `t3rpc.mjs` into `probes`.
2. Start `t3 serve --base-dir "$scratch/home" --host 127.0.0.1 --port 48357
   --no-browser "$scratch/repo"` with `HOME` and `T3CODE_HOME` both pointing
   to `"$scratch/home"`, `T3CODE_TELEMETRY_ENABLED=false` and a restricted PATH
   that excludes the installed provider CLIs. Keep the server output private.
3. Issue a short-lived session with `t3 auth session issue --base-dir
   "$scratch/home" --scope orchestration:read --scope orchestration:operate
   --ttl 10m --json`. Redirect the output to `"$scratch/secret/session.json"`
   with owner-only permissions.
4. Run `node "$scratch/probes/settle.mjs"` with `REPO="$scratch/repo"`,
   `T3_BASE=http://127.0.0.1:48357` and `FRAMES_LOG` pointing to a fresh output
   file, then stop the scratch server. Use a fresh scratch home for each
   recording because the probe uses fixed IDs.

For the pending-approval case, run the following from the repository root.
Pass the absolute executable paths. The script verifies the T3 digest,
creates a disposable home and Git repository, and prints the scratch
directory containing the redacted `frames.ndjson`. It binds loopback port
48358 and stops the sidecar at exit. The Codex app-server fixture speaks
JSON-RPC over stdio and never executes the command in the approval request.

```sh
env -i SHELL=/bin/sh T3CODE_TELEMETRY_ENABLED=false PATH=/usr/bin:/bin \
  /bin/bash docs/plans/2026-12-07-t3-chat-host-phase0/probes/settle-approval-run.sh \
  /absolute/path/to/pinned/t3 /absolute/path/to/node
```
