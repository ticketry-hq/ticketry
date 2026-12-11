# Workspace Runtime worktrees

Workspace Runtime owns the local Git checkouts used to isolate work for a Work
Item and tracks each checkout until the person removes it. It also owns the
tmux-backed terminal sessions agents run in.

## Language

**Move**:
Transfer a ticket's code and one chat to another Board Mac. The Git portion
observes the destination before checkpointing and carries code through the
Git remote. The conversation portion begins after the exact code commit is
confirmed. Avoid: handoff.


### Terminals

**Typed delivery**:
Backend-owned injection of text into a tmux session as if a user typed it:
wait for the provider's ready composer, paste the text, verify visibility,
then submit. Independent of any open frontend viewer, which merely observes
the result. Used to deliver one composed destination prompt to a continued
agent.
_Avoid_: viewer input, frontend typing, send-keys prompt

### Worktrees

**Task worktree**:
A Git worktree owned by one Work Item, with its own branch and a recorded base
captured when Ticketry creates it. Descendants share the nearest owner's task
worktree unless they have their own worktree record.
_Avoid_: Task checkout, ticket branch, agent worktree

**Run worktree**:
A child-owned task worktree created for a concurrent claim in a core parallel
campaign. Its `ephemeral = true` flag means Ticketry removes it after integration.
Its recorded base is the committed HEAD and named branch of the nearest usable
ancestor checkout, otherwise the module checkout. Detached HEAD is refused
before preparing a new creation operation or creating a checkout; choose a
named branch and start a new run. Previously recorded detached origins and
existing run rows are preserved without guessing a branch. Ordinary manual
worktree creation still supports detached HEAD. Uncommitted base changes are
reported but never copied. A subtree reset preserves the checkout and record.
_Avoid_: Shared campaign checkout, temporary terminal folder

**Merge turn**:
The FIFO, module-scoped admission Ticketry grants to one system Merge-step
attempt at a time. Waiting attempts do not deliver an agent prompt. A holding
attempt owns a recorded lease until integration or failure releases the turn;
other modules retain their own turns.
_Avoid_: Repository-wide lock, agent launch slot, pull-request merge queue

**Run-worktree integration**:
The local fast-forward of a core parallel child's recorded base branch after
its Merge step rebases, verifies the checkout, and repeats the preceding shell
checks. Ticketry records the integrated range and marks the run worktree
`integrated` before pipeline success can satisfy dependent siblings. This is
separate from pull-request worktree integration: it creates no pull request
and does not use a GitHub merge as its completion signal.
_Avoid_: Pull-request merge, Work Item completion, manual branch merge

**Run-worktree cleanup**:
The automatic reconciliation removal of an integrated, ephemeral run checkout,
its local branch, and its worktree record through the journalled WorktreeDiscard
operation. Cleanup waits until no live Agent Run or terminal resolves into the
checkout, Git reports it clean, and its branch tip equals the recorded successful
Merge tip. Missing integration evidence retains the checkout. Provider trust
entries remain in place, and no remote branch is touched. Manual task worktrees
are never candidates.
_Avoid_: Worktree cleanup, Work Item completion, remote branch deletion

**Work after integration**:
Dirty files or a changed branch tip in an integrated run checkout. Status reports
this condition while retaining the checkout for the owner's confirmed discard
or another Merge step; it does not silently remove post-integration work.
_Avoid_: Automatic cleanup candidate, failed integration

**Inherited worktree trust**:
The bound provider's directory-trust grant for a run checkout, authorized by
its existing trust of the module folder. Ticketry checks the module folder
before creation and grants inherited trust before launch; launch authority
still verifies the new checkout's trust.
_Avoid_: Implicit trust, global trust, trust bypass

**Nearest owner**:
The first Work Item with a worktree record found while walking from the
requested Work Item toward its ancestors. If no record exists, the top-level
Work Item owns the prospective checkout. Ancestry stops at the module, which
never owns a task worktree. Status and Changes retain an integrated owner's
record; launch resolution skips integrated records and continues toward the
nearest usable ancestor checkout, otherwise the module checkout.
_Avoid_: Always the top-level Work Item, module owner

**Integrated worktree**:
The `integrated` lifecycle state of a retained worktree record. Alongside
`active` and `conflict`, it describes the record's lifecycle independently of
live Git facts. Status and Changes still report the record until it is removed by run-worktree
cleanup or confirmed discard,
but launches use the checkout the Work Item would otherwise share.
_Avoid_: Removed worktree, active checkout, Work Item completion

**Module checkout**:
The ordinary Git checkout containing a module's configured folder. Ticketry may
offer Changes, commit, and push actions for it; a non-default branch may also
open a pull request to the repository's default branch. It is not owned by a
Work Item and is never eligible for worktree cleanup.
_Avoid_: Default worktree, task worktree, cleanup candidate

**Recorded base**:
The branch and commit from which Ticketry created a task worktree. The branch is
the intended pull-request target; the commit is the fixed starting point for
the worktree's cumulative changes.
_Avoid_: Current default branch, merge base, upstream

**Worktree pull request**:
A task worktree's one recorded association to a pull request that Ticketry
created as ready for review, with the worktree branch as its head and the
recorded base branch as its base. GitHub owns the pull request and its changing
state; Ticketry owns only the association. Recording a replacement forgets the
previous association, and other repository pull requests do not belong to the
task worktree.
_Avoid_: Repository pull request, related pull request, open PR

**Pull request state**:
GitHub's current account of whether a worktree pull request is open, closed, or
merged and whether it can merge. Ticketry reads this from GitHub rather than
retaining its own copy.
_Avoid_: Worktree status, cached PR, recorded merge state

**Retargeted worktree pull request**:
A mapped pull request whose GitHub base no longer matches the worktree's
recorded base branch. Its merge does not integrate the worktree, close the Work
Item, or permit cleanup.
_Avoid_: Integrated pull request, replacement pull request

**Unavailable pull request state**:
The unknown state reported when Ticketry retains a worktree's pull-request
association but cannot read the pull request from GitHub. It is never treated
as an absent, closed, or merged pull request.
_Avoid_: No pull request, deleted pull request, closed pull request

**Ticket worktree reconciliation**:
The check made when the owning Work Item is loaded. It reads the
mapped pull request from GitHub and asks the workflow to close the Work Item if
the pull request has merged into the recorded base; module-level worktree reads
never close Work Items.
_Avoid_: Background poll, startup scan, module-list transition

**Merge-preparation run**:
A user-requested agent run attached to the Work Item that owns the
task worktree. It may edit, commit, and push that worktree branch to make its
pull request mergeable when conflicts or failed required checks need code
changes, but it cannot merge the pull request or remove the worktree.
_Avoid_: Automatic repair, PR agent, main-story agent

**Worktree integration**:
The event in which the worktree pull request merges into its recorded base.
It asks the normal workflow to close the owning Work Item by moving it to
`Done`, without bypassing transition rules; closing the Work Item does not
integrate the worktree or mutate Git.
_Avoid_: Work Item completion, local landing, automatic integration

**Close a Work Item**:
Move the Work Item to its `Done` workflow state. This is distinct from closing
a pull request without merging it.
_Avoid_: Close the PR, integrate the worktree

**Cleanup candidate**:
A task worktree whose pull request has merged into the recorded base, whose
owning Work Item is in `Done`, whose checkout is clean, and whose branch has no
work after the merged pull-request head. Ticketry may offer it for confirmed
removal but does not remove it automatically.
Closing a pull request without merging never makes its worktree a cleanup
candidate.
_Avoid_: Completed worktree, closed worktree, disposable worktree

**Post-merge work**:
Uncommitted changes or branch commits that are not part of the merged worktree
pull request. They block cleanup and may be committed and sent through a
follow-up pull request, which replaces the worktree's recorded PR association.
_Avoid_: Merged work, cleanup candidate, stale branch

**Worktree cleanup**:
The user-confirmed removal of a cleanup candidate's local checkout, local task
branch, and Ticketry worktree record. It never removes the remote branch or
changes the GitHub pull request.
_Avoid_: Remote branch deletion, PR deletion, automatic cleanup
