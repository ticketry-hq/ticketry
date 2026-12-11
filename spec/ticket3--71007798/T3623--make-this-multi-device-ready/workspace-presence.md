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
- The applied [workspace operation receipt](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/create/settlement.rs)
  supplies origin for its exact Worktree ID. A receipt with `adopted: false`
  records `ticketry`. A generic matching Git adoption and a legacy row
  without creation evidence report `unknown`.

The [approved fresh-chat Move](proof-2-results.md) uses Ticketry's
[destination code transfer](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/move_code/local.rs).
It uses the tracked destination checkout and fast-forwards it when needed,
or calls Ticketry's journalled Worktree creation from the pushed ticket
branch. Reuse preserves recorded origin. A checkout Ticketry cuts is
`ticketry`, and a matching checkout indexed through generic Git convergence
remains `unknown` without creation evidence. The fresh ticket chat starts
in that verified checkout through the
[normal T3 launch](../../../studio/src-tauri/crates/execution/ticketry-chat-host/src/orchestration_commands.rs).
Starting the chat leaves Worktree origin unchanged.

The projection can read `t3` from an applied creation receipt for the
exact Worktree ID with `adopted: true` and `origin: "t3"`. No production
Ticketry entry point writes that receipt. A T3 thread's checkout path
identifies the checkout it uses. The standalone T3 handoff experiments
demonstrated T3-created checkouts outside Ticketry's Worktree index. Those
checkouts produce no board presence row. The [worktree index requirement](spec.md#runs-worktrees-and-live-chats)
for verified T3 adoption remains a separate scope decision. If retained,
it needs a supported entry point that binds authenticated T3 creation
evidence to the exact Git registration and owning Ticketry ticket when
settling the Worktree row and its receipt.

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

Every [active desktop Board link](../../../studio/src-tauri/crates/app/ticketry-desktop/src/desktop/board_sync_runtime/connections.rs)
runs a [workspace sync round](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/board_session.rs)
on a five-second interval. Each round refreshes local presence before
replication, including when there are no edits to send. Git probes run
before the short write transaction. The refresh rechecks local ownership
and observed row identities inside the transaction and writes only changed
facts. Later changes appear on the next successful refresh. The board
[replication allowlist](../../../studio/src-tauri/crates/worktracking/ticketry-board-sync/src/classification.txt)
keeps checkout and folder paths and creation receipts local.

## Verification

The [two-board fixture](../../../studio/src-tauri/tests/board_workspace_presence.rs)
uses local Git repositories and the production workspace sync round. It
checks that each Mac independently reports the same ticket and branch with
its own exact HEAD. It verifies `ticketry` for a created checkout and
`unknown` for one indexed through the normal Git adoption command. Its
GraphQL result checks exclude local paths and remote credentials. The
fixture also checks HEAD advancement, stale registration after checkout
removal, module unlinking, remote removal and retention of the last
observation while Git is unreadable.
