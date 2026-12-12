# Move the ticket worktree through Git

CDN-3694 moves code through the repository remote. The board link exchanges
the requested Work Item, the expected branch, a destination observation,
and the exact pushed commit. The destination receipting the Git transfer
does not move the conversation. Each Mac resolves local checkout paths from
its existing Worktree and Module Link owners.

The [Git port](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/status/git.rs)
runs bounded commands. The [Worktree create service](../../../studio/src-tauri/crates/execution/ticketry-workspace-runtime/src/worktree/create/service.rs)
owns construction and durable registration of a missing destination
checkout. [Worktree presence](workspace-presence.md) tells a caller which
destination to consider. The destination inspects Git again before any
mutation and when applying the pushed commit.

## Ordered operation

1. Request the destination's folder, worktree, branch, exact HEAD and dirty
   facts. Stop on missing folder, unreachable peer, a dirty checkout, a
   mismatched repository, or a destination commit unreachable from the
   source's current ticket branch. A clean destination on the same branch
   may already have the exact checkpoint from a lost receipt. Confirm that
   match by preparing the checkpoint before deciding whether to proceed.
   Keep the observed facts with a conflict.
2. If the source's tree is dirty, write the tracked and nonignored files
   into an isolated Git index and create a deterministic **sync checkpoint**
   commit. The source's working files, branch and regular index are still
   as observed.
3. Push only the expected ticket branch using the authority in the source's
   own Git configuration. The destination fetches from its own authorized
   remote and verifies the pushed commit. It rechecks its observation before
   fast-forwarding the existing checkout or creating the missing checkout at
   that commit. If Git would overwrite untracked files in the destination
   checkout, Move asks the person to move those files to a safe location on
   that Mac. Retry uses the exact pushed commit. A previously applied exact
   commit is acknowledged again.
4. Verify that the source still has the prepared branch, index and tree.
   Publish the prepared checkpoint to the source branch and index once the
   destination has acknowledged. Then the code phase can report success to
   the conversation phase.

The operation accepts no caller-selected command or parallel remote path.
A failed push or destination application leaves the source checkout and
index unchanged. The Git remote can retain a successfully pushed commit
when a later step fails. Repeating the same checkpoint and exact branch is
safe. Ignored files stay local. The verification fixture uses two disposable
repositories and one disposable bare remote. There is no live push in the
proof.
