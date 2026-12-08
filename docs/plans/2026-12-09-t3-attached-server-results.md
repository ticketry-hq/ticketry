Scratch root: /private/tmp/claude-501/-Users-karthik-merge-conflicts-ticketry-main/9ec14878-53e9-43d5-8472-3fe30ca9e985/scratchpad/p6.tZ4LtD

# Chat on my own T3 Code server: results (Phase 6)

Started 2026-12-09 01:26 IST. Budget 9 hours (no new slice after 08:26,
step D by 08:56, last commit by 10:26). Branch `feature/t3-chat-host-phase0`.
Plan: [2026-12-09-t3-attached-server-plan.md](2026-12-09-t3-attached-server-plan.md).

## Step 0

- Scratch root made with `mktemp -d` inside the session scratchpad, mode 0700.
- Plan and maps committed alone: `3b9fff7f docs(plans): Phase 6 attached-server plan`.
  The implementation review stays untracked.
- Baseline: see `.scratch/t3-chat-host/phase-6/evidence/baseline-failures.txt`
  (Rust all green; vitest 6 failures in 4 files, none in chat code).

## LLD (step B)

[`LLD.html`](../../.scratch/t3-chat-host/phase-6/LLD.html), decisions D-75 to D-97.
Checker passed; rendered at 1440 and 390 px with no overflow or page errors.

## Gates (step A)

| Gate | Result | Evidence |
| --- | --- | --- |
| G4 | Passed | `.scratch/t3-chat-host/phase-6/evidence/g4.ndjson`, `g4-extras.ndjson` |
| G5 | Passed | `.scratch/t3-chat-host/phase-6/evidence/g5.ndjson` |
| G6 | Passed | `.scratch/t3-chat-host/phase-6/evidence/g6.ndjson` |

Details: [`spike-results.md`](../../.scratch/t3-chat-host/phase-6/spike-results.md).
The stand-in ran in `desktop` mode, so the desktop sign-in policy and cookie
name were exercised.

## Slices

| Slice | State | Commits |
| --- | --- | --- |
| S1 | done: cleanup never confirms a run it cannot identify; watch, recovery and cleanup read only this environment's runs; a chat of the other server shows its own tab state | e00ff6bd |
| S2 | done: `server-mode.json` and `attached-server.json` written 0600 through one private-file writer; the bearer never formats | 556f31a9 |
| S3 | done: pairing links (three forms) parsed to a local port; connect reads the descriptor, refuses another protocol, asks the guard before the code is spent, exchanges, checks scopes; chat-view tokens and session reads over HTTP. Rule 17: only the pre-existing `host_config.rs:25` comment | 14aa5e18 |
| S4 | done: run-server names come from one scheme (`ticketry-r<n>` built-in, `tk<tag>r<n>` attached) taken from the `HostAccess` variant; overhaul-942 (two tags on one server leave each other alone) and the D13 length test pass. Rule 17: only the pre-existing comment | (this commit) |
| S5 | done: an attached launch reads the saved mode once, starts no installer or supervisor and polls the user's server (`AttachedHost`): Ready, Unreachable, `serverChanged` (D20, nothing signed in sent), `signInExpired`; launches, recovery, follow-ups and cleanup connect through it with the install's tagged names; overhaul-939 (tagged names, no `continueThreadsAfterServerUpdate`, across two starts) and D19 (no Rust source names a port in 3773–3783) pass. Rule 17: only the pre-existing comment | (this commit) |
| S6 | not started | |
| S7 | not started | |
| S8 | not started | |
| S9 | not started | |

## Where the code or the spike differed from the plan

- A third pairing-link form exists in T3's client: the hosted form
  `https://<hosted app>/pair?host=<origin>&label=…#token=<code>`. Following
  the plan's "if the spike found a different link form, follow the spike",
  Ticketry accepts it and takes the port from `host` (D10 unchanged).
- `GET /api/auth/session` answers `200 {authenticated:false}` for a revoked
  sign-in rather than 401; the attached host treats that as `signInExpired`.
- The root sign-in cannot revoke itself (`403 current_session_revoke_not_allowed`),
  so Disconnect keeps the "remove 'Ticketry' under Authorized clients" sentence.
- S1, D-76: the environment filter is strict (`t3_environment_id = ?`, no
  `IS NULL` branch). `launch_participant.rs` writes the environment id and the
  thread id in one update, and preflight's `chat-run-identity-incomplete`
  invariant forbids a `t3_thread` run with no environment, so a NULL row
  cannot be one of this server's runs. The LLD was revised to match.
- S3: the exchange body is form-encoded by hand (`reqwest` is built without
  its `form` feature; no dependency was added). A descriptor answering 503 (T3
  still starting) is "not answering", not "not T3". Connect refusals also
  include `ExchangeFailed` (a non-401 exchange failure), shown with the "did
  not answer as T3 Code" text. Nothing new is exported from `lib.rs` until the
  desktop uses it (S5/S6), to keep each slice's rebuild small on a nearly
  full disk.
- S4: the scheme lives in `NamesReconciled` (built from
  `HostAccess::run_server_names()` when the host is made), so
  `allocate_in`, `reconcile` and the participant take it through the object
  they already hold; `thread_names` takes it explicitly. The D13 length test
  sits in `ticketry-desktop`
  (`chat_launch_runtime_tests.rs`), because `allowed_provider_operations()`
  lives in `ticketry-mcp` (surfaces tier), which the chat host (execution
  tier) may not depend on; `RunServerNames` is exported for it.
- S4 finding (D13): every granted tool fits under `tk<tag>r<n>` up to
  n = 99999 (the longest operation is 45 characters: `mcp__` + 12 + `__` + 45
  = 64). The D13 test was not run red on its own; the slice's red was
  overhaul-942 with the scheme ignored. Today's built-in `ticketry-r<n>` fits the same rule only up to
  n = 99; built-in naming is unchanged tonight, as the plan says.
- S5: the launch mode is read in `AgentChatState::for_data_directory` (the
  chat views' state is built first, at `manage`) and copied into
  `DesktopServiceState` at `begin_chat_host`; the LLD placed the read in
  startup. One read, held for the launch, as the plan asks.
- S5: when the saved origin changes, the attached host reports one poll of
  `Starting` (no endpoint) before Ready on the new origin, so the watcher and
  recovery see a fresh Ready and the desktop closes the chat views (their
  navigation lock is fixed to the old origin) before the status event.
- S5: an attached launch's install status is a new `attached` state and every
  install command is refused `attachedServer` (the installer slot holds that
  refusal), rather than hiding the install rows only in the page.
- S5: overhaul-939 was not red on its own: its behavior (tagged names, no
  continuation patch) landed with S4 and S5a; the slice's reds were D20 (with
  the environment check off) and D19 (a probe file naming a port), and the
  desktop's `attached` install status (mapped to Checking).
- S5: under load (load average about 8) the full chat-host suite flaked once
  each in `supervisor_identity_tests` (`serve_count` 2) and `run_cleanup`
  ("thread did not go idle"); each passed alone 3 of 3, and the suite passes
  with `--test-threads=4`.
- S3 code is not called outside tests until S5, so the library build warns
  that its constants and functions are unused until then.
- S1: `RunThread` became the public three-way answer (`Thread`, `NoThread`,
  `OtherEnvironment`); the crate-private struct of that name in
  `child_threads.rs` was renamed `RunServerThread`. `ChatEndpoint::thread_for_run`
  now returns `Result<RunThread, ThreadLookupError>`, so a database error is
  never read as "no thread".

## Commands (section 9)

(filled in at step D)

## Refused, skipped, left behind

- About 02:20, disk at 7.5 GiB (rule 23): deleted the one test executable older
  than 90 minutes (`target/debug/deps/ticketry_chat_host-7fed1a941aff10ee`,
  44 MB). There were no `.dSYM` folders and no e2e result folders.

- About 02:00: I ran `git stash list` once (read-only, nothing stashed or popped)
  while checking the tree. Rule 24 forbids any `stash` command; recorded here.
  It changed nothing.
- S1 full vitest: the 6 baseline failures plus `overhaulTaskStageSkillWarningAcceptance`
  `[overhaul-820]`, which passed 3 of 3 runs alone (a timing flake under the
  single-worker load; S1 touches only `features/agent-chat`).

## Not seen on screen

(filled in at step D)

## Morning checklist

(filled in at step D)
