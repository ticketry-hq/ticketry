# Board workspace presence

CDN-3693 provides the path-free facts that Move and launch on another Mac
need before they offer a destination. The normal module and worktree
operations remain the local owners.

## Existing owners

- The [module link store](../../../studio/src-tauri/crates/worktracking/ticketry-work-management/src/module_links/store.rs)
  owns the local module-to-folder association. Presence checks the linked
  directory on the local Mac and observes the repository's configured
  origin through Git.
- The [worktree registry reader](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/status/registry.rs)
  observes the repository's own worktree registrations. The durable
  [Worktree](../../../studio/src-tauri/crates/foundation/ticketry-entities/src/worktrees/worktree.rs)
  rows identify which tickets own those registered checkouts. A folder
  check prevents a stale Git registration from claiming a deleted
  checkout. The registry can read branch and head together.
- The [workspace operation receipt](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/create/settlement.rs)
  identifies a checkout that Ticketry actually made. An adopted matching Git
  checkout alone provides no evidence of T3 Code origin. Old records without
  an authored creation receipt keep unknown provenance. A later verified T3
  adoption must record its origin explicitly.

The [normal T3 launch](../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/orchestration_commands.rs)
passes T3 an existing Ticketry checkout. A T3 thread's worktree path shows
which checkout it uses. Provenance remains unknown when Ticketry's
[Git convergence](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/create/executor.rs)
finds and adopts a matching registered checkout without a creation receipt.
If [Proof 2](proof-2-results.md) selects adoption, the destination
adopter must confirm that its T3 operation created the checkout, verify that
checkout against the repository's Git worktree registry, and settle the
Worktree row and an applied creation receipt with its `worktreeId`,
`adopted: true` and `origin: "t3"` in one transaction. Only the projected
origin is shared. The adoption path and its T3 creation evidence are pending.

## Board projection

| Fact | Identity | Published values |
| --- | --- | --- |
| Worktree presence | Board Mac and local Worktree ID | ticket and module identity, present, branch, HEAD, origin |
| Module folder presence | Board Mac and module ID | present, sanitized network repository address when known |

Every fact is independently owned by its named Mac. Relay retains the
original author identity. A peer's row cannot replace or remove another
Mac's observation. Repeated identical observations produce no new change.
A successfully observed removal publishes a false presence value for the
owner. An observation failure leaves the earlier record alone and carries no
filesystem details. Availability of the Mac and freshness of the connection
are independent from the last presence fact.

Absolute checkout paths, module link paths and local Git remote paths stay
with their existing records. Publish only a validated remote repository
address. Strip HTTP userinfo, query and fragment. Reject filesystem and
external-helper origins. Clone will obtain its fetch authority from a
separate explicit action.

Keep the local Worktree graph independent of the projection. A received
fact cannot become a local checkout, launch folder or provider directory.
The new read-only graph can serve a Move or launch chooser without exposing
protected local fields. The fact tables have no public mutator. Ownership
validation and observed Git facts are required to write them.

A bounded refresh runs from the board-sharing owner. It observes local
state before replication with existing GitPort argument vectors and can
be reused by the board link's periodic refresh. Open a short immediate
database transaction after Git checks. Confirm local link and worktree
identities still match the observations and write only changed projections.
File or Git changes after the observation appear on the next refresh.

## Verification

A disposable two-board fixture gives two Macs the same ticket and branch in
different checkout folders. It checks both owners remain independent and
that the received facts have branch, exact head and provenance fields but
contain no local path or remote credential. It advances one local HEAD,
removes the checkout, clears one module link and checks that only the
owning observations change after reconnection. The fixture adopts a
matching checkout through the normal command and verifies unknown origin.
It also distinguishes unreadable Git config from a missing remote and
verifies that the last observation survives an unreadable repository.
The fixture uses local Git repositories.
