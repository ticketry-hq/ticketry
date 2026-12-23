# Dependency-graph runs

Ticketry persists root-scoped campaigns that launch eligible direct children in parallel or serial order and exposes factual planning reads separately from execution.

Surfaces: browser, desktop
Editions: pocock, core

## Sub-features

- `dependency-graph-merge-queue` (core): Root Details shows the module Merge holder and FIFO waiters, refreshed live through the status feed.
- `dependency-graph-parallel-run` (core): Arm or press a selected branch's persisted parallel campaign, isolating concurrently claimed children in ephemeral run worktrees.
- `dependency-graph-serial-run`: Start the first eligible direct child and wait for its serial frontier to settle.
- `dependency-graph-active-run`: Restore the campaign's live-run affordance from persisted holding and status data.
- `dependency-graph-planning-read`: Read the current subtree and dependency edges without launching work.
- `dependency-graph-agent-execution`: Execute or reset a root campaign through scoped MCP tools.
- `dependency-graph-planning-projection` (core): Share project planning records through Apollo rather than a second execution model.

## How to get to it

Select a module and a work item with children, then open the **Details** region.
In core, click **Run subtree** or **Run subtree serially**; the selected branch
registers `normal-run-command` (Cmd+Enter) for parallel execution when
eligible, and serial execution has no dedicated default chord. Pocock shows
only **Run subtree serially**, and Cmd+Enter on an eligible branch starts that
serial run (CODING-2865). While a campaign descendant is live,
use **Open subtree run** to focus its run. The start box starts one
ticket's agent and is a separate action even on a branch; see
[Agent launch](agent-launch.md).

An authenticated agent can read `get_dependency_graph(root_task_id)` and invoke
`execute_dependency_graph(root_task_id, reset?, agent?)`. These are agent-facing
entry points, not a graph-canvas UI. The `studio/src/features/planning-graph`
domain supplies the project-wide Plan/Sprints read model; it has no separate
execution button or keymap action. [Agent Execution context](../../docs/eventcatalog/domains/agent-execution/index.mdx)
and the [execution context](../../studio/src-tauri/crates/execution/ticketry-agent-execution/src/graph_run_service/CONTEXT.md)
define the scheduling vocabulary.

In core, the subtree root's **Details** also shows a compact **Merge queue** for
its module, with an empty message when no children are waiting.

## Prerequisites

Use a persisted branch with module ancestry and a current issue-type/state
binding whose subtree-run capability is enabled. The provider, model, profile,
module folder and any required trust must permit launch; use a disposable
provider for automated execution. Children and blockers must have configured
workflow states. For automatic advancement, the root must remain armed and the
execution reconciliation service must be available. MCP calls obey the caller's
project/root authority. The project planning projection requires a selected
project; the Plan/Sprints UI is edition-gated (`sprintPlanning`) separately from subtree execution.

## Expected behavior

- The root Merge queue uses generated Stage Pipeline Run and Step Attempt
  reads scoped to its module. It shows the holder first, then waiting children
  in requested-at FIFO order with their queue positions and issue keys.
  Integrated attempts leave the queue. A `stage_pipeline_changed` status event
  refetches the rows without reload; Pocock omits this surface.

- Both subtree buttons share one capability gate. A branch without capability
  shows disabled controls with **Subtree execution is not available in this
  item's current state.** Loading the persisted holding hides the controls.
  Pending presses are guarded per control. Source: the subtree actions and
  `studio/src/app/shell/ticket-workspace/selected-ticket/details/internal/subtreeRun.ts`.
- The frontend reads `ExecutionGraphRunHolding` with a network-only query, then
  uses `CreateExecutionGraphRun` or `UpdateExecutionGraphRun` and writes the
  authoritative returned holding into Apollo. Serial sends `serial`; core's
  parallel press sends a null `executionMode`. Pocock sends `serial` on every
  press. A nonempty prepared-child list
  reports **Subtree run started.** or **Serial subtree run started.** An accepted
  press with no launches reports that every remaining work item is finished,
  blocked or already running. Refusal reports the error; a stale capability
  refreshes both capability and item state without automatically retrying.
- A previous run must be confirmed ended on its host before its child moves
  on, whichever host ran it. A serial frontier holds, and a retry of the child
  is refused `previous_run_unconfirmed`, while the child's chat run is still
  live, still ending (its T3 cleanup is not confirmed) or unknown because the
  chat host cannot answer. With no chat host installed Ticketry's own row
  decides: an ended chat run is over, and a live one holds the frontier with
  the reason `chat_host_unavailable:<run>` (`frontier_held_by` on the advance
  result, also logged) until a person ends it. A terminal run still needs its
  session terminated and its cleanup settled. The standing stays in Rust; no
  UI shows it (`execution/chat_run_standing.rs`,
  `graph_run_service/run_standings.rs`, `graph_run_service/claim.rs`).
- A root schedules only direct children, even though the factual graph read
  includes deeper descendants. Declared blockers must be satisfied, including
  blockers outside the subtree; the root's own blockers do not gate children.
  Archived, completed-group, cancelled-group and **Review** items satisfy a
  dependency in Core only when they own no run worktree outside the `integrated`
  state. An unintegrated run worktree keeps Core serial frontiers and external
  blockers waiting even after its owner reaches Review. Pocock ignores retained
  Core run-worktree rows when reading scheduling facts, including archived owners;
  manual worktrees never hold dependency satisfaction. Candidates sort by stored sequence then ID. Parallel claims all
  eligible children; serial selects the first and holds its frontier until the
  child is satisfied and both run and terminal are inactive. An ended,
  unsatisfied child requires a deliberate press. Durable claims prevent
  automatic replay from creating another launch. Graph Run mutations (press,
  reset, delete and the reconciler's `advance`) share one process-wide lock,
  whichever launch service each surface composed (CODING-2916). A press skips
  a selected child that another launch took after selection, such as a
  person's own start that took the child's Workflow chat role; a task shell or
  Added chat does not take the child, so the press launches beside it. Any
  other mid-press conflict still fails the press.
  Source: execution context, graph predicates and the Rust graph-run service
  tests.
- A deliberate press can revive inactive work after cleanup and refreshes
  policy/mode for future children while preserving existing claims. There is
  no prelaunch confirmation/cancel dialog on these controls. MCP reset clears
  the root header and claims before execution; reset alone does not terminate
  existing processes or change Work Items, dependencies or run worktrees.
  Runs retains immutable launch material after reset. The next press chooses
  an unused request generation, so a refreshed pipeline prompt or checkout
  cannot collide with the previous launch identity. The concurrent-press
  service regression checks the new generation, Agent Run and launch effect.
- The Details projection selects the newest live descendant run started at or
  after the persisted campaign's update timestamp. It displays a lifecycle
  badge and **Open subtree run**, hiding parallel and serial buttons. Completion
  restores the controls; a refusal can refresh a stale holding. This is a
  presentation projection, not the scheduler's direct-child frontier. Source:
  `studio/src/features/execution/usePersistedSubtreeRun.ts`.
- The MCP factual read returns current nonarchived subtree nodes with state,
  parent and internal blocker edges; it needs no campaign and launches nothing.
  A childless root returns `graph_empty`. Execution additionally evaluates
  external blockers and liveness. The project `PlanningGraph` query supplies
  epics, Stories, sprints, states and creation types to Plan/Sprints; that query
  neither arms nor advances graph runs.
- The Graph Run service decides the mode for every surface (GraphQL create
  and update, MCP execute and reset-and-execute) from the `parallelSubtreeRuns`
  capability (CODING-2865). An omitted mode means `parallel` in core and
  `serial` in Pocock. Pocock refuses an explicit `parallel` with the typed
  error `edition_capability_unavailable` (`GraphRunServiceErrorCode::EditionCapabilityUnavailable`)
  before it writes a header, claim or run; reset-and-execute refuses before it
  clears the ledger. A persisted Graph Run keeps its stored mode, so a parallel
  campaign armed before an install became Pocock still advances in parallel
  until a press refreshes it. The SDL does not differ between editions. Source:
  `studio/src-tauri/crates/execution/ticketry-agent-execution/src/graph_run_service/edition_mode.rs`.
- Core parallel claims create a child-owned ephemeral run worktree when another
  direct child is claimed in the same press/advance, is live, or owns an
  unintegrated run worktree. Module-folder trust is inspected before Git effects;
  an untrusted module rejects launch and records the reason on the child. A
  trusted module authorizes inherited provider trust for the newly created
  checkout, and nearest-owner launch resolution starts the child there.
  The journalled `WorktreeCreate` operation is keyed by the campaign claim
  generation, so replay converges on the same checkout. Its branch is
  `wt/CODIN-<sequence>-<slug>` and its checkout is under the worktrees directory
  (including `MUXED_WORKTREES_DIR`) and repository name. The recorded base is the
  shared checkout's named branch and committed HEAD. Detached shared HEAD is
  refused before preparing a new creation operation or creating a checkout;
  select a named branch and start a new run. Previously recorded detached
  origins and existing run rows are preserved without guessing a branch.
  Ordinary manual worktree creation still supports detached HEAD.
  Uncommitted base changes are excluded; the press returns `dirty_base_task_ids`
  and Studio reports that run worktrees contain committed changes only.
  Serial, lone parallel children, the start box, Run Now and transition-driven
  launches preserve their existing shared checkout; Pocock never creates run
  worktrees even when advancing a persisted parallel campaign. Retained Core
  run-worktree rows do not select Pocock launch paths or hold its dependency
  frontier, including archived run owners; ordinary manual worktrees retain
  their existing behavior. Pocock refuses direct pipeline advancement and
  completion and skips startup/periodic pipeline recovery, preserving Core
  pipelines for the next Core reopen. Public `scheduling_facts` edition tests
  and the retained-pipeline service regression cover this policy with SQLite
  and temporary Git fixtures; they do not establish native rendering. Top-level
  **+ Worktree** remains unchanged. Source: claim-time placement and Worktree
  create service; real-Git coverage in the graph-run harness.
- `execute_dependency_graph` arms a serial campaign in Pocock and describes
  itself as serial. In core (`ParallelSubtreeRuns`) it keeps the parallel
  campaign. The agent cannot choose the mode. Source:
  `studio/src-tauri/crates/surfaces/ticketry-mcp/src/launch_tools.rs`; proof:
  `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_graph_run_mode`,
  run once per edition.

Merge turns in core renew a 120-second lease roughly every 30 seconds. A
30-minute attempt ceiling fails with timeout feedback and releases the module's
turn. Lifecycle termination, cancellation, supersession and worktree discard
release the turn. Separate modules and repositories retain independent queues.
A dirty base checkout or an in-progress Git operation interrupts the Merge step
as `blocked_on_base`, preserving requested-at and consuming no attempt. A later
sweep requeues it once the base is clean. Startup probes durable integration:
applied effects finish as `integrated` once; unapplied effects return to
`waiting_for_turn` at their original queue position without consuming budget.
Retrying a held Merge pipeline retains the run worktree and gives it a fresh
budget. A start from the start box on a held child starts an Added run in that worktree while the
pipeline keeps its hold and Merge evidence. See [Stage pipelines](stage-pipelines.md).

A child paused on a dirty base retains its original FIFO request order in the
Merge queue. `studio/src/test/overhaulModuleMergeQueueAcceptance.test.tsx`
covers that retention and live status convergence through generated reads.

## Verifying it

Merge restart, queue position, attempt budgets, timeout cleanup and retained-worktree resume are covered by the public-service tests under `studio/src-tauri/crates/execution/ticketry-agent-execution/tests/it/`, including `stage_pipeline_recovery.rs`, `stage_pipeline_merge.rs` and `stage_pipeline_lifecycle.rs`. Run `CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it stage_pipeline`. Browser graph cases do not simulate an in-flight Git integration crash.

Edition preservation is covered by `execution_graph_facts::edition_controls_run_worktree_dependency_gates`, `execution_graph_facts::edition_controls_archived_run_owner_scheduling_visibility`, and `stage_pipeline_startup::pocock_public_pipeline_commands_preserve_retained_core_run`. The scheduling tests run in both editions; the Pocock pipeline case reopens retained Core records and proves public advance/completion refuse while startup and periodic reconciliation preserve them. These service tests do not establish browser or native execution.

Browser feature cases live in `studio/e2e/features/dependency-graph-runs.spec.ts`;
only passing runner evidence verifies the cells below.

Scope controls to `getByRole('region', { name: 'Details' })`, then use the exact
button names above; there is no dedicated subtree-button test ID. Check
`aria-busy`, disabled state, lifecycle badge and toast, then read `graphRuns`
by root identity and the launched children's Agent Run/Terminal Session records.
Reload/reselect to verify the holding and active affordance; restart evidence
must also establish authoritative state and settled terminal cleanup.

| Existing coverage | Narrow command | Proof limit |
| --- | --- | --- |
| `studio/src/test/overhaulPocockSubtreeRunAcceptance.test.tsx` (Pocock config, CODING-2865): a branch shows only **Run subtree serially**, with the Cmd+Enter hint; Cmd+Enter and click send `serial`; a leaf shows neither button; an active run shows **Open subtree run** and Cmd+Enter starts nothing | `bun run --cwd studio test:pocock src/test/overhaulPocockSubtreeRunAcceptance.test.tsx` | Mocked runtime/GraphQL. |
| `studio/src/test/overhaulSubtreeRunAcceptance.test.tsx` (core config): guarded Cmd+Enter, which only **Run subtree** carries, shape dispatch, missing binding, `overhaul-21` repeated press, `overhaul-57` serial/shared gate, `overhaul-339` persisted active affordance, `overhaul-340` refusal refresh | `bun run --cwd studio test src/test/overhaulSubtreeRunAcceptance.test.tsx` | Mocked runtime/GraphQL; no external provider or native renderer. |
| `studio/src/features/execution/mutationTransport.test.ts` and `studio/src/features/execution/graphRunRequestMode.test.ts`: holding read, restricted create/update, omitted mode, authoritative cache write, and the edition's request mode (Pocock always `serial`; core passes through, with omitted sent as null) | `bun run --cwd studio test src/features/execution/mutationTransport.test.ts src/features/execution/graphRunRequestMode.test.ts` | Transport contract with fixtures. |
| `studio/src/features/planning-graph/planningModel.test.ts`: project planning adaptation, Story filtering, backlog/state and identity rules | `bun run --cwd studio test src/features/planning-graph/planningModel.test.ts` | Planning projection only. |
| `studio/src-tauri/tests/graph_run_service.rs`: policy refresh, reset, races (including a slow parallel press against `advance` on a separately composed launch service, and a child taken mid-press by a person's Run item but not by a task shell, in `graph_run_service/taken_child.rs`), durable replay, settled retry, serial satisfaction/termination and external blocker advancement. Edition split (CODING-2865): Pocock resolves an omitted mode to serial and refuses explicit parallel with a typed error, both through the service and through public GraphQL create/update. A persisted parallel campaign advances in parallel in both editions. The parallel-press proofs are core-only | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test graph_run_service`, and again with `--features edition-core` | SQLite/service harness with injected terminal runtime; no paid provider/native rendering. |
| `studio/src-tauri/tests/slice6_execution_proof.rs` / `slice6_execution_recovery.rs`: composed-runtime Studio and MCP presses. `a_studio_press_arms_the_editions_campaign` proves the edition's omitted mode and Pocock's typed refusal of a parallel create/update. The parallel-press proofs return early in Pocock | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test slice6_execution_proof --test slice6_execution_recovery`, and again with `--features edition-core` | CI runs the whole Rust suite in each edition leg of the `editions` job (`Rust tests (pocock)` and `Rust tests (core)`). |
| `studio/src-tauri/crates/execution/ticketry-agent-execution/tests/it/execution_graph_facts.rs`: current graph without campaign, external blockers, liveness/claims and scope failures | `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --test it execution_graph_facts` | Factual read/service seam only. |
| `studio/scripts/desktop-subtree-stub.test.mjs`: subtree stub launch identity (factual prompt, run id, bridge, hook), per-run complete/hold → release/exit-after-move → exit control, per-run records, bounded MCP retry | `bun run --cwd studio test:e2e:desktop:providers` | Fixture construction/contract only, with a stand-in bridge; no Ticketry, campaign or paid provider. |
| `studio/scripts/desktop-subtree-acceptance.mjs` (CODING-2852): desktop serial campaign in the built edition. It asserts the running edition first; the Pocock `serial` case has three held `Implementation` children, one start at a time in stored sequence, native focus through **Open subtree run**, Review in UI and data, run/tmux end before the next start, restored controls, no parallel **Run subtree**, and duplicate/orphan checks through existing reads. Every wait samples through the shared `campaign-observer` (CODING-2936): a duplicate or unexplained orphan seen once fails the case even after it disappears; a dead pane or dead stub for an unfinished, uncompleted run is an orphan; only a launch (run before session) or an exit (stub stopped/completed, reconciliation pending) may last, for at most 10 s; reads are ordered so the non-atomic inventory/run/record reads cannot invent or hide one (`studio/scripts/desktop-subtree-acceptance/campaign-observer.test.mjs`) | `bun run --cwd studio test:e2e:desktop:subtree` (pure checks: `test:e2e:desktop:subtree:checks`) | Disposable `codex`-compatible stub provider on a private tmux socket; no paid provider or network model call. There is no launch-claim read, so claims are counted through agent runs. |
| `studio/scripts/desktop-subtree-acceptance/` core fixture and `parallel` case (CODING-2854): with `TICKETRY_EDITION=core` the journey ends onboarding after the first module, builds the minimal workflow (Implement/Review/Done, Story and Implementation, agent-allowed Implement → Review, prompted bindings, **Run subtree** on Story/Implement) through the generated workflow operations over native `graphql_execute`, then runs `serial` and `parallel`. `parallel` presses **Run subtree** with every stub held and requires all three children live at once with distinct runs and private tmux sessions before any release, then Review, ended runs, empty tmux and restored controls | `TICKETRY_EDITION=core bun run --cwd studio test:e2e:desktop:subtree` | Same stub/tmux limits. The workflow planner adopts states and types that already exist by name, so it also runs on a build that still seeds reviewed defaults. |
| `studio/scripts/desktop-subtree-acceptance/recovery-case.mjs` `recovery` case, both editions (CODING-2855): a held serial campaign survives a SIGKILL while child 1 is live (same agent run and unchanged private tmux inventory, no new start through a settle window, **Open subtree run** back after reload, the re-adopted stub's MCP move succeeds through its bridge after the restart) and an orderly quit after child 2 moved to `Review` but before it exited (the stub exits while Ticketry is down; the next start ends child 2's run and starts child 3 exactly once). The in-flight orphan check runs after each restart and the campaign finishes with the shared final checks | `bun run --cwd studio test:e2e:desktop:subtree` (either edition; pure checks: `studio/scripts/desktop-subtree-acceptance/recovery-checks.test.mjs`) | Same stub/tmux limits. Ticketry keeps exited panes (`remain-on-exit`), so while it is down the exited child leaves a dead-pane session; the case requires that pane dead and the stub/bridge PIDs gone, and the session gone after the restart's reconciliation. That dead pane is the observer's one explicit downtime exception: it passes only as an exit in flight because the stub's completion record exists. |
| `studio/src/test/overhaulSubtreeRunAcceptance.test.tsx`: guarded Cmd+Enter, shape dispatch, missing binding, `overhaul-21` repeated press, `overhaul-57` serial/shared gate, `overhaul-339` persisted active affordance, `overhaul-340` refusal refresh, `overhaul-845` dirty-base feedback, `overhaul-846` module trust refusal feedback | `bun run --cwd studio test src/test/overhaulSubtreeRunAcceptance.test.tsx` | Mocked runtime/GraphQL; no external provider or native renderer. |
| `studio/src/features/execution/mutationTransport.test.ts`: holding read, restricted create/update, omitted mode and authoritative cache write | `bun run --cwd studio test src/features/execution/mutationTransport.test.ts` | Transport contract with fixtures. |
| `studio/src-tauri/tests/graph_run_service.rs`: policy refresh, reset, races (including a slow parallel press against `advance` on a separately composed launch service, and a child taken mid-press by a person's Run item but not by a task shell, in `graph_run_service/taken_child.rs`), durable replay, settled retry, serial satisfaction/termination and external blocker advancement. Edition split (CODING-2865): Pocock resolves an omitted mode to serial and refuses explicit parallel with a typed error, both through the service and through public GraphQL create/update. A persisted parallel campaign advances in parallel in both editions. The parallel-press proofs are core-only. `studio/src-tauri/tests/graph_run_service/run_worktrees.rs` and `studio/src-tauri/tests/graph_run_service/run_worktree_placement.rs` add real temporary Git metadata, inherited trust, launch cwd, replay/reset, serial/lone-child placement, later live sibling, dirty-base exclusion and unintegrated dependency coverage | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test graph_run_service`, and again with `--features edition-core` | SQLite/service harness with injected terminal runtime; no paid provider/native rendering. |
| Chat-run standing (Phase 3 S3): `studio/src-tauri/tests/graph_run_service/chat_standing.rs` refuses a chat child's retry `previous_run_unconfirmed` while its host answers Ending or Unknown and admits it once Ended, and holds a serial frontier until the chat run is Ended; with no chat host it retries an ended chat child and holds the frontier on a live one with `frontier_held_by` set until it is ended. `graph_run_service/claim.rs`'s unit tests cover each standing and the no-host refusal; `ticketry-agent-execution/tests/it/run_ending.rs` covers ending a chat incumbent on replacement | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test graph_run_service chat_standing`; `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --lib claim`; `cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --test it run_ending` | Fake chat host answering scripted standings; no T3 sidecar. No browser case: nothing browser-observable changes. |
| `studio/src-tauri/tests/mcp_graph_run_mode.rs`: real MCP socket execute with two committed child worktrees, inherited Codex trust, exact branch/path/base and launch cwd in core; shared-checkout serial mode in Pocock | `cargo test --manifest-path studio/src-tauri/Cargo.toml --test mcp_graph_run_mode`, and again with `--features edition-core` | Disposable provider and real tmux; no paid provider. |
| `studio/scripts/desktop-subtree-acceptance.mjs` (CODING-2852): desktop serial campaign in the built edition. It asserts the running edition first; the Pocock `serial` case has three held `Implementation` children, one start at a time in stored sequence, native focus through **Open subtree run**, Review in UI and data, run/tmux end before the next start, restored controls, no parallel **Run subtree**, and duplicate/orphan checks through existing reads | `bun run --cwd studio test:e2e:desktop:subtree` (pure checks: `test:e2e:desktop:subtree:checks`) | Disposable `codex`-compatible stub provider on a private tmux socket; no paid provider or network model call. There is no launch-claim read, so claims are counted through agent runs. |
| `studio/scripts/desktop-subtree-acceptance/` core fixture and `parallel` case (CODING-2854, extended by CODING-2830): with `TICKETRY_EDITION=core` the journey builds the minimal workflow through generated operations. `parallel` now uses a two-child worktree/Merge journey: both held providers must be live simultaneously with separate agent runs, tmux sessions and run checkouts, then finish the synthesized Merge pipeline, show Review and pass final duplicate/orphan checks | `TICKETRY_EDITION=core bun run --cwd studio test:e2e:desktop:subtree` | Disposable stub/tmux only. The workflow planner adopts states and types already present by name. Pure checks do not prove native execution. |


The numbered subtree cases are part of `studio/docs/overhaul-acceptance.md` and
`bun run --cwd studio test:overhaul`. The disposable desktop harness
`studio/scripts/desktop-agent-acceptance.mjs`, invoked with
`bun run --cwd studio test:e2e:desktop`, covers a single stage run and restart
journey, not a dependency campaign. The separate
`bun run --cwd studio test:e2e:desktop:subtree` journey covers a native serial
campaign and crash/quit recovery of a campaign in both editions, and a native
parallel campaign in core. The case list is fixed per edition:

| Edition | Desktop subtree cases | Command |
| --- | --- | --- |
| Pocock (default) | `serial`, `recovery`, `parallel-absent` | `bun run --cwd studio test:e2e:desktop:subtree` |
| core | `serial`, `parallel`, `recovery`, `parallel-merge-held` | `TICKETRY_EDITION=core bun run --cwd studio test:e2e:desktop:subtree` |

CODING-2830 extends desktop `parallel` with integration proof and adds
`parallel-merge-held` to core and `parallel-absent` to Pocock under the same
command. The core cases observe
two child-owned checkouts through provider CWD, Details and the Changes **Run**
badge, root Merge queue progress, FIFO fast-forward integration and physical
checkout removal. The held case exhausts three failed Merge attempts for one
child, observes **Held at Merge**, the retained path and **Open Changes**,
then confirms **Discard**, while its sibling integrates. Pocock requires the
parallel control, run checkout, Merge step and queue to be absent on the same
hierarchy. See the [desktop journey](../../studio/e2e-desktop/README.md).
Pure edition/campaign checks are fixture evidence; native execution is proved
only by running the desktop command successfully.

CI (`.github/workflows/ci.yml`, job `desktop-subtree`) gates every push to
`main` and every same-repository pull request on both legs, in parallel with
the `desktop` job and with `fail-fast: false`. A failing leg uploads
studio/test-results/ (generated screenshots, DOM, Rust logs, tmux inventory, pane

output and the `subtree-stub/` records) as `desktop-subtree-diagnostics-<edition>`.
`studio/scripts/desktop-subtree-acceptance/ci-gate.test.mjs` in `test:e2e:desktop:subtree:checks` keeps that job's matrix
equal to the journey's editions. The browser feature suite is not run in CI.
This map was verified against source/tests, without a live walkthrough.

## End-to-end suite

Suite: studio/e2e/features/dependency-graph-runs.spec.ts

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| `dependency-graph-parallel-run` | @case-graph-parallel-launch @case-graph-parallel-frontier | n/a: Campaign controls submit immediately and have no cancel dialog. | @case-graph-parallel-empty-recovery @case-graph-run-worktree-trust | @case-graph-parallel-empty-recovery | @case-graph-parallel-launch @case-graph-parallel-frontier | @case-graph-parallel-launch @case-graph-parallel-empty-recovery @case-graph-parallel-frontier |
| `dependency-graph-serial-run` | @case-graph-serial-launch @case-graph-frontier-blockers | n/a: Serial launch has no confirmation or cancel dialog. | @case-graph-empty-recovery | @case-graph-empty-recovery @case-graph-empty-disabled | @case-graph-serial-launch | @case-graph-serial-launch @case-graph-frontier-blockers |
| `dependency-graph-active-run` | @case-graph-serial-launch | n/a: Open subtree run focuses an existing run without confirmation. | n/a: The active affordance is a read-only projection; campaign request refusals are covered by the serial and parallel rows. | @case-graph-empty-disabled | @case-graph-serial-launch | @case-graph-serial-launch |
| `dependency-graph-planning-read` | @case-graph-factual-planning @case-graph-frontier-blockers | n/a: Factual graph reads do not mutate or launch work. | @case-graph-empty-disabled | @case-graph-empty-disabled | @case-graph-factual-planning | @case-graph-factual-planning |
| `dependency-graph-agent-execution` | @case-graph-mcp-execute | n/a: MCP reset clears claims and is not process cancellation. | @case-graph-mcp-reset | @case-graph-mcp-empty | @case-graph-mcp-execute @case-graph-mcp-reset @case-graph-mcp-empty | @case-graph-mcp-execute @case-graph-mcp-reset @case-graph-mcp-empty |
| `dependency-graph-planning-projection` | @case-graph-apollo-projection @case-graph-projection-empty-recovery | n/a: The project planning projection is a read-only query. | @case-graph-projection-empty-recovery | @case-graph-projection-empty-recovery | @case-graph-apollo-projection | @case-graph-apollo-projection @case-graph-projection-empty-recovery |

All cases run in a browser with the real Rust GraphQL/MCP adapter.
Browser UI and enabled MCP campaigns use the disposable provider through the
real terminal-launch service. The suite provisions its minimal Story and
Implementation workflow through public GraphQL operations when Core's catalogue
is empty; Story subtree execution stays disabled until each case enables it.
`@case-graph-mcp-execute` enables the Story binding, executes through MCP and
checks the edition's mode (`serial` in Pocock, `parallel` in core). It checks
that repeated presses and reset-and-execute preserve live provider and terminal
identities without duplicate launches, while reset recreates the campaign
header; authoritative Graph Run, Agent Run and Terminal Session reads establish
state and cleanup. `@case-graph-mcp-empty` covers childless execute/reset refusals
and accepted empty launch frontiers without runs or terminals through the same
MCP entry point. `@case-graph-mcp-reset` retains the closed-door refusal: execute and reset
both return `subtree_run_not_enabled` and leave the authoritative campaign
unchanged. These are automated coverage declarations; passing runner evidence
is required to establish execution. Graph mutation requests are observed, never
replaced with successful responses.
The shared cases (`@case-graph-serial-launch`, `@case-graph-empty-recovery`,
`@case-graph-empty-disabled` and `@case-graph-frontier-blockers`) own
**Run subtree serially**, **Open subtree run** and the planning read, and every
Graph Run request they send is `serial`. In Pocock they require **Run subtree**
to be absent; there `@case-graph-serial-launch` starts the campaign with
Cmd+Enter and checks the shortcut hint on **Run subtree serially**. Parallel
presses appear only in the `@edition-core` cases `@case-graph-parallel-launch`,
`@case-graph-parallel-empty-recovery` and `@case-graph-parallel-frontier`;
`TICKETRY_EDITION=core bun run --cwd studio test:e2e:feature dependency-graph-runs`
runs them.
| `dependency-graph-merge-queue` | @case-graph-merge-queue | n/a: read-only module queue | n/a: generated-read failure displays unavailable; browser coverage remains a gap | @case-graph-merge-queue | @case-graph-merge-queue | @case-graph-merge-queue |

The feature runner owns disposable profiles, fixture process and private tmux
cleanup. Provider completion waits for the runtime's 15-second lifecycle sweep
through authoritative ended-run history and fixture process absence. Resume
eligibility is checked separately. Parallel fixture cleanup waits for both
provider exit and absence of the run from the public Terminal Session list
before its idempotent close. Ended-run history and process absence can precede
hosted-exit cleanup settlement; an explicit termination must not compete with
that cause-bound effect. Debug subtree checks
default to `RUST_MIN_STACK=16777216`, matching the desktop subtree harness;
an explicit environment override is preserved.

## Relevant code

- `studio/e2e/merge-status-support.ts`: controlled generated reads and status SSE fixtures for browser rendering cases.

- `studio/src/features/execution`: Graph Run operations, mutation transport and persisted active-run projection.
- `studio/src/features/planning-graph`: Apollo project planning query, adaptation, convergence and refresh; no independent execution engine.
- `studio/src/app/shell/ticket-workspace/selected-ticket/details/SubtreeRunAction.tsx`, `studio/src/app/shell/ticket-workspace/selected-ticket/details/SerialRunAction.tsx`, `studio/src/app/shell/ticket-workspace/selected-ticket/details/internal/subtreeRun.ts` and `studio/src/app/shell/ticket-workspace/selected-ticket/details/IssueDetail.tsx`: buttons, capability, feedback and descendant selection.
- `studio/src/app/navigation/keymapBindings.ts`: Cmd+Enter default.
- `studio/src-tauri/crates/execution/ticketry-agent-execution/src/graph_run_service` and `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/graph`: persisted scheduling and factual reads.
- `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/graph_run` and `studio/src-tauri/crates/execution/ticketry-agent-execution/src/execution/reconciliation`: restricted Graph Run mutations and automatic advancement.
- `studio/e2e/graph-campaign-workflow-support.ts`: creates the minimal disposable workflow through generated operations when core starts without seeded Story/Implementation types.
- `studio/src-tauri/crates/surfaces/ticketry-mcp/src/launch_tools.rs` and `studio/src-tauri/crates/surfaces/ticketry-mcp/src/read_tools.rs`: agent graph entry points.
- [Several chats on one ticket ADR](../../studio/docs/adr/0016-several-chats-on-one-ticket.md): Graph Run launches are Workflow runs. Eligibility, retry cleanup and serial frontiers consider Workflow runs, so an Added run does not block a campaign.

## Gotchas

- `dependency-graph-parallel-run` and `dependency-graph-planning-projection` are
  `(core)` sub-features (`parallelSubtreeRuns`, and the Plan-only consumers of
  `PlanningGraph`). Pocock renders no **Run subtree** (CODING-2865), so every
  case that presses it carries `@edition-core` and only `(core)` rows cite it
  (drift-check rule 10). Shared cases check the edition only to assert whether
  that control is absent or present.

- **Subtree** is the read scope, not recursive launch permission. The factual
  read omits external blocker edges; their absence does not prove a child can
  launch. Work-item workflow state and run/terminal liveness remain separate.
- Genuine launches require a configured real or disposable provider and runtime
  services. Mocked launch lists prove UI feedback only. Browser/xterm evidence
  cannot prove native libghostty rendering, desktop focus or native retention;
  those require a desktop build. No paid-provider execution was performed here.
- An armed header alone is not live work. The active affordance depends on
  status delivery and campaign timestamps; the serial frontier also requires
  termination. Resetting claims while processes still run is not cancellation.
- The old [Context Map](../../CONTEXT-MAP.md) contains pre-crate-split links and
  projection wording. Follow the linked current execution context and source
  above for graph semantics; neither the planning read nor a success toast is
  proof of a completed campaign.

The source-08 reconciliation preserves current Pocock serial and explicit reset refusals. Cases [overhaul-891] and [overhaul-892] add dirty-base and module-trust feedback; focused temporary-Git run-worktree tests cover isolated checkout placement.

The serial-launch browser case selects the returning root by its persisted row
identity because the accessible row label also contains its live-run badge.
It still verifies the visible run controls, opened terminal and settled campaign.

- Enabled MCP browser campaigns use the owning disposable profile's trusted Git base in core. Their teardown holds live pipeline agents before discarding owned run checkouts. Exact success replies include `dirty_base_task_ids`, which is empty for these clean bases in both editions.
