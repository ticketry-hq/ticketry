# Engine-owned stage pipeline evidence

`StagePipelineRun` and `StagePipelineStepAttempt` are migrated SeaORM entities registered with Seaography for generated reads, relations, filters and ordering. Generated mutations remain private (`mutation: false`). They record an immutable launch-policy snapshot and transactional execution evidence, rather than user-authored configuration.

- Create-one: private. A caller cannot select a decision, issue, worktree, snapshot, attempt number, lease or initial execution status. The resident stage-pipeline service creates these rows only after launch-policy admission and ownership checks.
- Create-batch: private. An arbitrary batch cannot claim the issue's single active pipeline owner, serialize attempts, acquire the module Merge turn or satisfy an authenticated execution grant.
- Update: private. Optional generated filters cannot bind one current attempt and atomically advance its lease, agent lifecycle, Git journal evidence and pipeline state. Caller patches must not forge a completed attempt or integrated commit range.
- Delete: private. Removing a pipeline or attempt can erase recovery/cleanup evidence while an agent or Git effect remains active. Public deletion therefore has no supported product contract.

GraphQL aliases, column codecs, skips and entity filters preserve generated read behavior but cannot own cross-row execution sequencing or authenticate an external Git effect. Guards and database uniqueness/JSON constraints support admission and fencing; they cannot substitute for immutable launch snapshots, compare-and-swap Git ref writes, interruption recovery or lease renewal. SeaORM hooks on isolated rows cannot coordinate those effects transactionally.

The smallest internal write seam is the existing stage-pipeline service: private `records`, `advance`, `agent`, `shell`, `merge`, `leases`, and recovery modules own SeaORM transactions and post-commit wakeups. Authored configuration remains an allowlisted Launch Binding patch under its workflow revision. The explicit retry operation is recorded in the operation registry because retrying held execution is an orchestration action, not ordinary evidence-row CRUD.

Drift prevention: generated SDL tests withhold all four write families for both entities; workflow candidate tests enforce admission; stage-pipeline integration tests prove sequencing, restart and hold behavior. Workspace runtime recovery tests prove already-landed immutable journal adoption and retention of new child commits without journal evidence. Cleanup additionally requires the recorded integration tip to remain an ancestor of the current base and the retained branch to equal that tip. All Git and database fixtures are temporary; these checks do not mutate live app data.
