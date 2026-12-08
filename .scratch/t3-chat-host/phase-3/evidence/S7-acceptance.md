# Phase 3 S7: acceptance close-out (2026-12-08)

Branch `feature/t3-chat-host-phase0`, base 432ed90c. LLD rev 3, plan §8.

## Headline

The deterministic cases 926 to 930 pass. Live, all six cases pass signed out
on Claude after the cleanup fix (see "Defect and fix"). The first live run
failed the serial retry after a sidecar SIGKILL at its last step.

## Deterministic cases (fake chat host)

| Case | Test | Result |
| --- | --- | --- |
| 926 | `ticketry-agent-execution` `tests/it/chat_host_acceptance.rs::replacement_terminal_to_chat` | pass |
| 927 | same file, `replacement_chat_to_terminal` | pass |
| 928 | same file, `serial_retry_after_host_outage` (D-28 order) | pass |
| 929 | `ticketry-mcp` `tests/chat_host_acceptance.rs::story_ideas_to_review_on_chat` | pass |
| 930 | same file, `ended_thread_cannot_act_as_run` | pass |

The rows are in `studio/docs/overhaul-acceptance.md`, and the gate length is 930.
931 to 935 (Phase 5) and 936 to 938 (Phase 4) are left as they are: the gate's
explicit list now runs 1 to 930 and then 931 to 938, with no gap.

## Gates

- `cargo test -p ticketry-agent-execution --test it chat_host_acceptance`: 3 passed.
- `cargo test -p ticketry-mcp --test chat_host_acceptance`: 2 passed.
- `bun run --cwd studio test:overhaul`: both gate tests pass (the id list and the
  matrix order). In the full run, overhaul-52 failed once under load; run alone
  it passed 3 of 3. It is not touched by S7.
- `bun run --cwd studio test:e2e:features --check`: no violations.
- `bun run --cwd studio test:e2e:feature ticket-chat-runs`: see the hand-off
  report.

## Live: `studio/src-tauri/tests/ticket_chat_acceptance_live.rs`

The test ran against pinned t3 0.1.14 through the guarded wrapper, on port
47333, with a scratch HOME, T3 home and data dir, and provider Claude. The
scratch provider home is signed out: every turn ends "Not logged in", and T3
lists it `failed`.

| Case | Result | Exercised | Not exercised (needs a signed-in turn) |
| --- | --- | --- | --- |
| replacement_terminal_to_chat | pass | Killed once, with the chat destination prepared and nothing sent to T3 or registered yet. Then T3 accepted the launch; thread folder = task worktree, branch `ticketry-893`; run server registered. | none (a refused destination is overhaul-926) |
| replacement_chat_to_terminal | pass | The terminal started only after chat cleanup was `confirmed`, with no live server left. The server is gone from T3. | a busy chat replaced in one press |
| serial_retry_after_sidecar_outage | pass (after fix) | Down: `chat_host_unavailable`, nothing written. Back after the restart: the retry's own end confirms the cleanup on its first attempt (server removed, gone from T3) and the retry starts on Chat; a later press starts on Chat with a thread, launch `accepted`. | `previous_run_unconfirmed` while the host is back: only a cleanup that cannot confirm (a busy turn) reaches it (overhaul-928). Before the fix it appeared only because of the defect |
| story_ideas_to_review_on_chat | pass | Chat run live with its own server registered; a person's moves Todo, In Progress, Done | the agent-origin move through MCP and the human-only refusal (overhaul-929 covers both) |
| ended_thread_cannot_act_as_run | pass | Stop → cleanup `confirmed`, server gone from T3, `removed_at` set | a resumed thread's write being refused (overhaul-930) |
| chat_default_without_task_worktree | pass | A saved default of `t3_thread` with no host pressed → T3Thread; thread folder = module checkout, branch `main` | none |

Graph Run and campaign-child standing are cited from
`src-tauri/tests/graph_run_service/chat_standing.rs` and `chat_campaign.rs`.

### Defect and fix: cleanup never confirmed after a sidecar restart

Steps:
1. A chat run's turn settles. T3 lists it `failed`.
2. The watcher is stopped and a person presses Stop. Cleanup is now `pending`.
3. The sidecar is SIGKILLed, and the supervisor restarts it.

Results after the restart:
- The environment id matches.
- The run's server row is `registered/removed`, and T3 no longer lists the server.
- `ChatRunHost::end_and_confirm` answers `Pending: "the thread did not go idle"`.
- The journal stays `interrupted` with 5 attempts, which is past
  `LIVE_CLEANUP_RETRIES = 3`, so live polls stop retrying it.
- Every Chat press on that ticket is refused `previous_run_unconfirmed`.

Overhaul-928 passed because the fake host confirms on request.

Causes, found in the scratch T3 store. Threads from earlier SIGKILLed runs were
still `queued` and still switched on `ticketry-r1`, `ticketry-r2` and
`ticketry-r4`.
1. **Reused names.** Each run started a fresh Ticketry database against the
   persistent T3 home. Reconcile reserved only the names in T3's settings, and
   cleanup had already removed those, so `ticketry-r1` was handed out again.
   `child_threads` then counted the old threads as the run's children.
2. **Orphaned turns.** No process settles a turn that a SIGKILL left
   `queued`, so an interrupt never brings it to idle.

Fix (product, `ticketry-chat-host`):
- `run_servers::reconcile` also tombstones every `ticketry-r<n>` that a thread
  in T3's shell snapshot names, switched on or off, archived threads included.
  Cleanup switches the run thread's server off, so a reset database beside a
  surviving T3 home would otherwise reuse `ticketry-r1` (review finding 2).
  `ShellThread::named_servers` feeds tombstoning, and `enabled_servers` (on
  only) still decides which threads are a run's children.
  `launch_recovery` reads the shell first; while it cannot, no name is handed
  out.
- `run_cleanup::stop_one_thread` ignores a run only when T3 holds it: status
  `queued`, `queueHeld: true`, and no `startedAt` of its own
  (`ThreadProjection::without_held_unstarted_runs`). No wall clock is read
  (review finding 1).
  - In T3 0.1.14, restart recovery puts a run it found in flight back as
    `queued` with `queueHeld: true`.
  - Only a person's web or mobile send releases a held run.
  - An unheld queued run may still be started by the live sidecar when the run
    before it ends, because Ticketry's `run.interrupt` sends no `holdQueue`.
    Such a run is kept and waited for, as is a run reported running.

  The previous rule compared `requestedAt` with `server-runtime.json`'s
  `startedAt`, so a clock step could drop an unheld queued run.
  `queued-run.cancel` (option a) was not needed.
- Past `LIVE_CLEANUP_RETRIES`, the slow tick's recovery pass still drains the
  row. The LLD defines no later state. A test now pins this.

Regression tests are in `src/run_cleanup_restart_tests.rs`:
- `a_name_an_old_thread_still_switches_on_is_never_handed_out_again`: red
  before the first fix.
- `a_name_an_old_thread_switched_off_is_never_handed_out_again`: red against
  99c739f0, which handed out `ticketry-r1`.
- `a_held_queued_turn_that_never_started_counts_as_stopped`
- `an_unheld_queued_turn_is_waited_for_whatever_the_clocks_say`: a clock step;
  red against 99c739f0, which confirmed.
- `a_turn_running_from_before_the_sidecar_restarted_is_still_waited_for`: red
  against the first, broad rule.
- `a_held_turn_that_had_started_is_still_waited_for`
- `a_cleanup_past_the_live_retries_is_confirmed_by_the_slow_tick`

`cargo test -p ticketry-chat-host` passes: 380 tests, 2 ignored.
`cargo test -p ticketry-agent-execution --test it chat_host_acceptance` passes
3 tests.

Live after the fix, the whole file ran on port 47333: 6 passed.
- Serial record: the cleanup confirmed on attempt 1, `end_and_confirm` now
  answers `Ok`, and the previous turn is `failed`.
- `sidecar_started_at` was read from the record.
- Fix 1 was the one exercised. The scratch T3 store still holds the old threads
  that switch on reused names.
- Fix 2 was not exercised live, because the signed-out turn was already
  `failed`. Its coverage is deterministic.
- After narrowing, the serial case passed again on 47333, with the cleanup
  confirmed on attempt 1 and the provider folders unchanged. The scratch store
  supports the narrowed rule: turns requested at 09:12 were still `queued`
  after the 09:49 restart.
- The live case now accepts either of D-28's branches at the retry, with
  `cleanup_at_retry` asserted.
- After the review fixes, the serial case and the new
  `restart_queue::held_queued_turn_after_sidecar_kill_confirms` passed on
  47333, and the provider folders were unchanged.
- In the new case, the turn was `starting` at the SIGKILL. After the restart T3
  listed it `queued`, `queueHeld: true`, never started. `end_and_confirm`
  answered `Ok` and the cleanup was `confirmed`, so the held-queue rule is now
  exercised live.

## Provider folders

- Before and after listings: `~/.claude/projects` had 97 entries before and
  gained none. `~/.codex/sessions` gained 0 files. This held again after the
  live rerun of the fix, against fresh listings and the originals.
- Transcripts and config went only to the scratch HOME, `.claude` and `.codex`.
  Codex state appeared there even with provider Claude.
- Codex was not run. The sidecar passes only HOME, so `CODEX_HOME` cannot be set
  per run; Claude was enough.

## Deviations

- The terminal side is scripted (`ScriptedTerminal`) so the gate never touches
  a person's tmux server.
- 930 is reworded. A handshake with an ended run's credential is accepted by
  design, so the run can still end itself; every write is refused
  `caller_run_inactive` on the old and new connections.
- Plan §8 AC-10 and the Serial progression bullet now follow D-28's order. This
  is recorded as a deviation.
- Steps that need a turn are printed as `not_exercised` and are covered by the
  fake-host cases.
