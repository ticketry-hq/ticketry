# CDN-3623 two-Mac acceptance

Use this after the feature build is ready. Mac A and Mac B use the same
Ticketry archive, edition, full source commit, harness files and run UUID.
They use two disposable Ticketry profiles, a private scratch Git repository,
disposable tickets and chats, and already authorized T3 Code links. The
[design checklist](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/two-mac-checklist.md)
has the full cases and the earlier walkthrough results.

## Scratch checks

From the repository root:

```sh
bun test scripts/t3-multi-device-proof/acceptance.test.mjs
bun test scripts/t3-multi-device-proof/probe.test.mjs
bun scripts/t3-multi-device-proof/acceptance.mjs list
```

The probe uses fake T3 servers on ephemeral loopback ports. The acceptance
tests use synthetic files and a local fixture process. For the optional
standalone runs, use the commands in
[Proof 1](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/proof-1-results.md#opt-in-scratch-server-check--cdn-3679)
and [Proof 2](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/proof-2-results.md#isolated-t3-code-0114-check).
They reuse `scratch-link.mjs` with verified standalone releases, temporary
homes and scratch ports outside 3773–3783. Keep development and fixtures
away from the installed T3 Code profile and ports.

## Package once and transfer

On the build Mac, set `proof_source` to the clean checkout that produced the
final bundle, `proof_app` to that bundle's absolute `.app` path, and
`proof_harness` to this script directory. Use a bundle built for both Macs'
architecture and read its edition from the build invocation. Use a clean
checkout of the exact source for building, separately from any local harness
edits. A preflight binds the received archive to the builder's reported
commit and edition. The builder supplies that provenance.

```sh
proof_commit=$(git -C "$proof_source" rev-parse HEAD)
git --no-optional-locks -C "$proof_source" status --porcelain=v1
proof_run=$(uuidgen | tr '[:upper:]' '[:lower:]')
proof_send=$(mktemp -d /private/tmp/cdn3623-send.XXXXXX)
/usr/bin/ditto "$proof_app" "$proof_send/Ticketry.app"
/usr/bin/ditto -c -k --keepParent "$proof_send/Ticketry.app" "$proof_send/Ticketry.zip"
tar -czf "$proof_send/harness.tgz" -C "$proof_harness" \
  acceptance.mjs acceptance-cases.mjs acceptance-listener.mjs acceptance-package.mjs README.md
printf 'Run %s\nSource %s\n' "$proof_run" "$proof_commit"
(cd "$proof_send" && shasum -a 256 Ticketry.zip harness.tgz)
```

Expect empty Git status. Send `Ticketry.zip` and `harness.tgz` through the
approved file-transfer channel, for example AirDrop. Send the run UUID,
commit, edition and both hashes through the trusted handoff. Copy the same
archives to each Mac's inbox. When the harness is already in the approved
linked workspace, use the exact reviewed copy of the four scripts there.

For execution through T3 Code, select the **existing linked environment**
and its authorized disposable project for Mac B in T3 Code, then use an
ordinary thread there to run the shell snippets below with role `B`. Select
Mac A's environment for role `A`. The receiving operator can also run the
same commands in their local Terminal. Give a linked thread only the scratch
inbox and the fixed commands for this run. Confirm the selected environment
and the operator's A/B assignment before proceeding. Open and operate the
GUI in the corresponding logged-in Mac session. If the agreed link or
workspace is unavailable, record the affected checks as blocked.

## Preflight and open a disposable profile

On each Mac, create an inbox with `proof_inbox=$(mktemp -d /private/tmp/cdn3623-inbox.XXXXXX)`
before copying the two archives there. Set `proof_role` to `A` or `B`,
`proof_run` to the shared UUID, `proof_commit` to the full commit,
`proof_edition` to `pocock` or `core`, and `proof_archive_sha` and
`proof_harness_sha` to the two received SHA-256 values.

```sh
test "$(shasum -a 256 "$proof_inbox/harness.tgz" | cut -d ' ' -f 1)" = "$proof_harness_sha" &&
  tar -xzf "$proof_inbox/harness.tgz" -C "$proof_inbox"
```

Continue after the harness checksum and extraction succeed.

```sh
proof_script="$proof_inbox/acceptance.mjs"
proof_zip="$proof_inbox/Ticketry.zip"
bun "$proof_script" preflight "$proof_role" "$proof_run" "$proof_commit" \
  "$proof_edition" "$proof_archive_sha" "$proof_zip" > "$proof_inbox/preflight.json"
```

Preflight reads and hashes files only. Compare the run, source commit, edition,
archive SHA and harness SHA across both baseline preflight receipts. After
they match:

```sh
proof_root=$(bun "$proof_script" prepare "$proof_inbox/preflight.json" "$proof_zip") &&
  cat "$proof_root/provenance.json"
```

Prepare prints a local scratch path and writes the prepared receipt there.
Compare `appVersion` and `executableSha256` on both Macs. Use a bundle admitted
by macOS on both Macs. A Gatekeeper refusal blocks that Mac's launch.

From the Mac's GUI Terminal with `proof_root` set to that prepared directory,
start the staged binary. The data-directory overrides keep login registration
and global MCP registration out of this scratch launch. Use a GUI session
reserved for the walkthrough so Dock actions apply to the intended copy.

```sh
(
  umask 077
  cd "${proof_root:?Set proof_root to the prepared scratch directory}/home" || exit 1
  exec /usr/bin/env -i PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin \
    HOME="$proof_root/home" CFFIXED_USER_HOME="$proof_root/home" TMPDIR="$proof_root/runtime" \
    TICKETRY_DATA_DIR="$proof_root/data" TICKETRY_PRODUCT_DATA_DIR="$proof_root/data" \
    MUXED_DATA_DIR="$proof_root/data" MUXED_FORCE_SQLITE=true \
    MUXED_TMUX_SOCKET=cdn3623 TMUX_TMPDIR="$proof_root/tmux" TICKETRY_T3_PORT=47838 \
    "$proof_root/Ticketry.app/Contents/MacOS/ticketry"
) >> "${proof_root:?Set proof_root to the prepared scratch directory}/ticketry.log" 2>&1 &
proof_pid=$!
```

Skip global provider setup and explicitly select **My T3 Code** in Ticketry.
Use normal T3 Code sign-in for this scratch Ticketry connection and the
existing qualifying links for the device run. Keep tokens and raw logs on
the Mac. Use the same launch command and root after Quit, and refresh
`proof_pid`. Quit from the app when finished, then retain the private
scratch directory until any findings are resolved.

## Run and record

Before sharing, run the fixed PID-scoped listener check once on each Mac.
Run it again after sharing/join, with `on` in place of `off`. It checks the
staged process's listeners in Ticketry's Board port range and records
counts of `127.0.0.1` and other binds.

```sh
bun "$proof_script" listener "$proof_root" "$proof_pid" off >> "$proof_inbox/evidence.jsonl"
bun "$proof_script" list
```

| Case | Do this in the native UI |
| --- | --- |
| `board-sync` | Stop at the Join confirmation and verify the target really is the disposable board before approving replacement. Observe the backup in that scratch profile. Use one ticket and two different edits to test both directions, then reopen both apps and verify a new edit arrives. `A-to-B` means A hosts and B joins. For the reverse join use a fresh pair of profiles and a new shared run UUID. |
| `live-chat` | Start a disposable chat on one Mac, then view and type into it from the other. Confirm the same harmless turn and reply on the owning Mac. Here `A-to-B` means the viewer is A and the owner is B. |
| `move` | Test Send to and Move here with an idle disposable chat and scratch Git remote. Compare the destination's `git rev-parse HEAD` to the pushed full commit. Confirm both tabs, the preserved mark and one fresh destination chat. `A-to-B` means A owned the original. |
| `remote-launch` | Enable consent at the destination on the scratch board. Launch from the other Mac and confirm one run, correct Person, destination checkout and scoped tools. Verify an existing chat stays live. `A-to-B` means A asked B to launch. |
| `window-close` | With background operation on, use the red close button, verify sync while that PID is still alive, reopen from the Dock, then Quit and check the peer notice. Record `local` on the Mac whose window closed. |

Record one status per listed check in order. For example, from Mac B after
observing all four Move checks for a chat originally on A:

```sh
bun "$proof_script" record "$proof_root/provenance.json" move A-to-B 0.1.15 lan \
  pass pass pass pass >> "$proof_inbox/evidence.jsonl"
```

Use the actual local T3 Code version and route, or `unknown` when you could
not verify either. Use `fail` for an observed mismatch, `blocked` when a
prerequisite prevented a check, and `not-run` for a check you skipped. A
preflight receipt supports blocked and unrun rows if staging was impossible.
The case summary reports `fail` before `blocked` before `not-run`, and
reports `pass` when every check passes. A successful `record` exit means the
row was written. Read the row's status for the outcome. Missing rows are
unrun. Match the two Macs' receipt fields before combining the results.
Share the JSONL and the prepared receipts, with any scratch commit IDs needed
to support a finding. Keep logs, raw screenshots, hostnames, account names,
pairing codes, URLs and real data paths out of shared evidence.

## Operator checkpoint and final live cases

Get the operators' agreement before replacing or removing a board, editing
both worktrees for a conflict, or deliberately interrupting a connection.
Use only disposable boards and Git branches, and review the scratch backup
before proceeding. Record leave, removal and conflict under
`leave-remove-conflict`. Run these final live cases after the smoke steps:

1. **`retry-and-clone`.** Exercise loss of the reply *after* the destination
   started for Move and remote launch. Verify the first start at the owner and
   Retry the exact original operation. A peer already unreachable at request
   time is a different case. Record the reply-loss checks as blocked if the
   available setup cannot isolate that point. On separate fresh scratch items,
   test the missing-folder clone continuation and stale launch after consent
   is withdrawn. Direction is request origin to destination.
2. **`remote-workflow`.** Exercise a transition that depends on a Workflow
   chat owned by the other Mac, first while unreachable, then after recovery.
   Verify the Added chat survives the Workflow action. Close a scratch ticket
   while its run owner is away and verify owner-side cleanup on catch-up.
   Direction is author to owner.
3. **`version-recovery`.** Use a separately identified pair of test bundles
   for a deliberate Board version mismatch. Record both receipts and verify
   local edits survive the pause and sync once both versions match. For T3
   Code compatibility, use the design's
   [incompatible chat case](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/two-mac-checklist.md#incompatible-remote-t3-code)
   on an approved disposable linked setup. Record blocked if such a setup
   is unavailable. Direction is observer to affected peer.
4. **`signed-login-update`.** Use the signed build and a dedicated disposable
   macOS user with its default fresh Ticketry data, outside the scratch override
   launch. The operators control login, Quit and update installation locally.
   Follow the design's [hidden-login and update checklist](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/two-mac-checklist.md#background-operation-and-hidden-login--cdn-3701-and-cdn-3702).
   Record the signed artifact and update identity separately when they differ
   from the smoke package.

## Reuse

- The existing [standalone harness](scratch-link.mjs) owns temporary T3 Code
  processes and links for the transport fixtures. The
  [desktop installation fixture](../e2e-verify/desktop-installation.mjs)
  supplies the SQLite, data-directory and private tmux pattern for the
  packaged walkthrough.
- The stock app bundle and existing T3 Code environment selection supply
  build and device configuration. The received archive and its receipt bind
  that configuration to an individual attempt.
- The new code verifies and stages those bits, checks the scratch process's
  Board binds, and records a fixed set of operator observations. The cases
  follow the [design checklist](../../spec/ticket3--71007798/T3623--make-this-multi-device-ready/two-mac-checklist.md).
