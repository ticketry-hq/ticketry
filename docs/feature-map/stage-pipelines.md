# Stage pipelines

Core stage launch snapshots sequence agent and shell work, with a system-owned Merge step for parallel run worktrees.

Surfaces: browser, desktop
Editions: core

## Sub-features

- pipeline-merge-progress (core): Child Details shows the Merge phase, queue position and holder, failure output, and integrated range.
- pipeline-merge-note (core): State launch configuration explains that parallel subtree runs append a read-only Merge step.
- pipeline-held-run-item (core): A person's Run item adds a separate run beside a running or held pipeline and preserves its Workflow ownership.

## How to get to it

Open a module's Stories list, choose `Configure <state name> state`, and select
an issue-type tab. The launch configuration shows `Parallel subtree runs append
a Merge step.` There is no editable Merge control.

Select a child in the Stories list and open **Details** to see **Pipeline progress**
when generated pipeline reads contain a Merge attempt.

## Prerequisites

Build core and configure a task-level issue type with workflow membership for
the selected state. Browser tests provision a disposable workflow through the
existing workflow fixtures; core projects start with no authored task workflow.

## Expected behavior

The Merge note is read-only and appears in core. Pocock omits it. Authored
pipelines cannot contain the reserved `merge` kind; binding writes reject it.
Ticketry appends Merge to the immutable launch snapshot only for a child owning
an unintegrated run worktree. A single-agent binding gets an agent step followed
by Merge; Pocock never appends it. If that binding has no unique agent-allowed
outgoing edge, synthesis still launches the two steps. After integration, the
pipeline is Held with an instruction to configure a pipeline success state;
Ticketry never chooses an arbitrary successor.

A refused final state move holds the pipeline after its completed steps. Retry
retries only that move, even after automatic removal of the integrated checkout;
it preserves the original snapshot and passed Merge evidence without delivering
another agent prompt or repeating Git integration. An unresolved synthesized
success target can be repaired by configuring a pipeline success state or a
unique agent-allowed outgoing edge. An already captured target remains pinned,
and current workflow permissions still govern the move. A person's Run item
starts the stage pipeline when the ticket's workflow is free. While a pipeline
is running or held, Run item starts an Added run in the ticket's resolved
checkout. The pipeline retains its own snapshot, attempts and checkout
record. An explicit Retry of a failed Merge still requires its retained
checkout. Recovery also recognizes older success holds
that pointed at a passed, integrated Merge attempt. A prior exhausted Merge
Retry can leave earlier passed attempts on its cancelled predecessor; the
completed cursor and matching terminal attempt still permit the final move
without replaying those steps. The real-Git public-service regression
`post_integration_success_retry` covers final Retry after cleanup and service
recomposition, and independent Run item delivery in the shared checkout after cleanup.

Core exposes explicit Retry through the project-scoped MCP tool
`retry_stage_pipeline_step`, which takes the pipeline run ID. Studio reads
pipeline progress through generated queries. Its desktop and browser runtime
contracts have no pipeline Retry action.

When the success edge hands off to Review, delivery resolves the checkout again
after integration. A live Implement session continues only when its recorded
Agent Run working directory matches that destination. Otherwise Ticketry uses
fresh launch and replacement in the shared ancestor or module checkout, including
when Review has its own pipeline. Later sibling integrations therefore remain
visible from the shared checkout.

Merge attempts wait FIFO for their module's turn without typing into the agent
session. They rebase, verify the real checkout, rerun earlier shell checks, and
fast-forward the recorded base. Attempt reads expose phase, base tip and
integrated range. Failures release the turn and retry within the three-attempt
budget; exhaustion holds the pipeline and preserves the checkout.
If the base advances during a Merge turn, verification fails that attempt,
releases the turn, and includes the exact expected/actual-tip output in the next
Merge prompt. Three successive base movements exhaust the budget and hold the
pipeline; base movement is not a budget-free interruption.

Parallel run creation requires a named branch in the shared checkout. A
detached HEAD is refused before preparing a new creation operation or creating
a child checkout, with instructions to select a named branch and retry. A
previously prepared detached creation retains its recorded commit identity and
cannot create a checkout during startup reconciliation. Ordinary opt-in
worktree creation still supports detached HEAD. Existing detached run rows are
preserved; this preflight does not retrofit their Merge destination.

Child Details shows waiting queue position and the holder key, rebasing, re-running
checks, integrating, integrated with the committed range, paused because the
base checkout is dirty, failed attempt n of 3 with expandable **Last failure
output**, and held. The status feed refetches generated reads without a reload. Pipeline events also refresh owning worktree status and checkout lists so retained integrated checkouts update while Details or the Changes switcher is open.
Both this surface and the root Merge queue are absent in Pocock.

Shell execution continues in an owned worker when a reconciliation pass reaches
its operation deadline. Startup and periodic sweeps skip a still-owned attempt,
so they do not start a duplicate check. After composition restart, an abandoned
executing Shell attempt is recorded as `interrupted` and automatically retried
without consuming its failure budget. A Shell repair owned by an agent keeps its
agent recovery path. Successful shell-first and late-child checks continue to
the following agent step without another manual launch.

Merge recovery uses an injectable clock, a renewed 120-second lease and a
30-minute attempt ceiling. Owner-caused base dirtiness or a Git operation in
progress records an `interrupted` attempt in `blocked_on_base`, retaining queue
position and budget until a clean-base sweep. Startup probes journalled Git
integration before adopting `integrated` or restoring `waiting_for_turn`.
A held Merge retry retains its checkout and starts with a fresh budget.

## Verifying it

`ticketry-workspace-runtime/tests/detached_run_base.rs` exercises real Git
through public creation and integration services: detached creation has no
checkout, ref, status or journal effects, then an explicit named-branch retry
reaches Merge without advancing an unrelated branch. Run
`cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-workspace-runtime --features ticketry-edition/edition-core --test detached_run_base --test detached_prepared_run_base`.
The second regression reconciles a recorded detached creation after the shared
checkout switches branches, proving refusal with the original intent preserved.
This runtime regression does not establish browser launch-error rendering.

`ticketry-agent-execution/tests/it/post_integration_handoff.rs` covers an
integrated child entering Review in the shared checkout with sibling work and
authoritative Agent Run working-directory readback, plus a Review pipeline
replacing a live agent in the integrated checkout. Run
`RUST_MIN_STACK=16777216 CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it post_integration_handoff`. The debug pipeline regression requires a 16 MiB worker stack.
This runtime regression does not establish native rendering or browser delivery.

`ticketry-agent-execution/tests/it/post_integration_success_recovery.rs` exercises
real workflow transitions and Git integration through the public pipeline and
cleanup services. It covers success-edge repair after checkout removal and
retention of completed evidence. `stage_pipeline_held_merge.rs` uses production
Run item delivery with a disposable provider boundary and real Git worktree.
It covers first Workflow kickoff, Added runs beside running and held ownership,
and explicit Merge Retry. `stage_pipeline_restart.rs` verifies direct pipeline
creation preserves a completed hold and its integration evidence.
Run `RUST_MIN_STACK=16777216 CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it`.
These runtime cases do not establish native provider execution.

Merge recovery is exercised through the public service in `ticketry-agent-execution/tests/it/stage_pipeline_{recovery,startup,base,orphan,cleanup,lifecycle,schema_upgrade}.rs`: injected-clock leases and hold ceilings, composition restart, applied-effect adoption, dirty-base interruption, lifecycle races, cleanup failure and schema upgrades. Run `CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it stage_pipeline`. These runtime tests do not establish browser or native provider acceptance.

`ticketry-agent-execution/tests/it/stage_pipeline_shell_recovery.rs` exercises
real Shell execution through the public pipeline service across a cancelled
waiter, service recomposition, startup and periodic sweeps. It checks automatic
agent delivery and durable attempt readback. Its restart case drops the execution
runtime, confirms the Shell descendants stop, then verifies startup
records interruption and retries at the same attempt number. Run
`RUST_MIN_STACK=16777216 CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it stage_pipeline_shell_recovery`.
`studio/src-tauri/tests/graph_run_service/shell_deadline.rs` additionally drives
a late child through the public graph-run service and production reconciliation
composition. `late_child_shell_first_survives_pass_deadline_and_production_recomposition`
checks automatic shell-first advancement after the pass deadline and service
recomposition. Run
`RUST_MIN_STACK=16777216 CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry --features edition-core --test graph_run_service late_child_shell_first`.
The mapped browser suite below does not exercise Shell execution, reconciliation
deadlines or composition restart; these remain runtime-service regressions.

`stage_pipeline_base.rs` also drives three real base commits through the public
pipeline service, checking moved-base failure output, numbered retries, released
Merge turns, and Held exhaustion with the checkout retained. Run
`RUST_MIN_STACK=16777216 CARGO_INCREMENTAL=0 cargo test --manifest-path studio/src-tauri/Cargo.toml -p ticketry-agent-execution --features ticketry-edition/edition-core --test it stage_pipeline_base`.

`studio/src/test/overhaulPipelineMergeNoteAcceptance.test.tsx` mounts the production launch
configuration and checks both edition branches and absence of writes. The
browser case below opens and reopens the production state overlay. Runtime
queue, generated-read and real-Git integration tests cover service seams;
this browser suite does not prove native provider delivery or a full pipeline
configuration editor.

`@case-pipeline-merge-progress` drives the production child Details surface with
controlled generated pipeline reads and SSE status frames, then checks the
integrated range after reload. It verifies rendering and status convergence;
it does not launch a real Git Merge.

`@case-pipeline-held-run-item` calls the browser development adapter's Run item
route against an authored binding and a disposable terminal provider. It checks
that a second start after a refused final move creates a separate run and keeps
the same held pipeline row.

The core `@case-run-worktree-details-switcher` in [Worktrees and changes](worktrees-and-changes.md) completes real agent and Merge steps through a disposable provider’s authenticated MCP bridge and checks the already-open checkout switcher updates to **Integrated · cleanup pending** while a live provider retains the checkout. Its public status and list reads verify the retained lifecycle state.

The desktop subtree harness adds core `parallel` and
`parallel-merge-held` (CODING-2830), driving real stub agents and Git through
native desktop launch. It checks FIFO Merge queue progress, fast-forward
integration, automatic checkout removal and three-attempt exhaustion with a
retained checkout and confirmed Discard. Run
`TICKETRY_EDITION=core bun run --cwd studio test:e2e:desktop:subtree`.
Pocock's `parallel-absent` requires no Merge step or queue:
`bun run --cwd studio test:e2e:desktop:subtree`. See the
[desktop harness](../../studio/e2e-desktop/README.md). Pure harness checks do
not establish that either desktop journey ran.

## End-to-end suite

Suite: studio/e2e/features/stage-pipelines.spec.ts

| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |
| --- | --- | --- | --- | --- | --- | --- |
| pipeline-merge-progress | @case-pipeline-merge-progress | n/a: read-only pipeline progress | @case-pipeline-merge-progress | n/a: no row exists without a Merge attempt | @case-pipeline-merge-progress | @case-pipeline-merge-progress |
| pipeline-merge-note | @case-pipeline-merge-note | @case-pipeline-merge-note | n/a: static read-only note | n/a: note requires workflow membership | @case-pipeline-merge-note | @case-pipeline-merge-note |
| pipeline-held-run-item | @case-pipeline-held-run-item | n/a: Run item has no confirmation step | @case-pipeline-held-run-item | @case-pipeline-held-run-item | @case-pipeline-held-run-item | @case-pipeline-held-run-item |

## Relevant code

- `studio/src/features/stage-pipelines`
- `studio/e2e/merge-status-support.ts`: controlled generated reads and production SSE feed fixture.

- `studio/src/features/workflows/LaunchConfigurationForm.tsx`
- `studio/src/test/overhaulPipelineMergeNoteAcceptance.test.tsx`
- `studio/e2e/features/stage-pipelines.spec.ts`
- `studio/src-tauri/crates/execution/ticketry-agent-execution/src/stage_pipeline/`
- `studio/src-tauri/crates/execution/ticketry-agent-execution/tests/it/stage_pipeline_merge.rs`
- `studio/src-tauri/crates/foundation/ticketry-entities/src/execution/pipeline_reads_tests.rs`
- `studio/src-tauri/crates/worktracking/ticketry-work-management/src/work_management/stage_pipeline.rs`

## Gotchas

The Merge step is owned by Ticketry; showing the note does not write a binding.
An expired turn lease does not itself authorize a second process to mutate Git.
The current UI retains the existing single-agent launch editor; a complete
pipeline configuration editor is separate work.

The [engine evidence write audit](../seaography-overrides/stage-pipeline-evidence.md) records the four private write families. Recovery retains a checkout without immutable integration intent, and cleanup verifies the recorded tip remains in the current base. `ticketry-workspace-runtime/tests/it/run_worktree_integration/recovery.rs` and `tests/it/integrated_run_cleanup.rs` cover an already-landed integration followed by new child commits and a base moved away from the landed tip.
