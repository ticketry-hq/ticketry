import type { GitRequest, GitVerdict } from "./gitAction";

/** What is compared, before and after, when no answer came. Null is what the Mac did not say. */
export interface GitFacts {
  readonly dirty: boolean | null;
  readonly commits: number | null;
  readonly unpushed: number | null;
  readonly pullRequestUrl: string | null;
  /** “worktree” while the ticket has one. */
  readonly worktree: string | null;
  readonly base: string | null;
  readonly ahead: number | null;
  /** How the ticket's newest merge with conflicts stands, by its id. */
  readonly merge: { readonly id: string; readonly outcome: string } | null;
  /** Where the branch that receives a merge stands. */
  readonly destinationCommit: string | null;
}

export const NOTHING_KNOWN: GitFacts = {
  dirty: null,
  commits: null,
  unpushed: null,
  pullRequestUrl: null,
  worktree: null,
  base: null,
  ahead: null,
  merge: null,
  destinationCommit: null,
};

const doneIf = (done: boolean): GitVerdict => (done ? "done" : "not_done");
const grew = (before: number | null, after: number | null) =>
  before !== null && after !== null && after > before;

/** Whether the work happened, from what the Mac says of the checkout now. */
export function gitVerdict(request: GitRequest, before: GitFacts, after: GitFacts): GitVerdict {
  switch (request.action) {
    case "commit":
      return after.dirty === null
        ? "cannot_tell"
        // An agent may have changed more files since.
        : doneIf(!after.dirty || grew(before.commits, after.commits));
    case "push":
      return after.unpushed === null
        ? "cannot_tell"
        : doneIf(after.unpushed === 0 || grew(after.unpushed, before.unpushed));
    case "createPullRequest":
    case "replacePullRequest":
    case "followUpPullRequest":
      // The Mac keeps the address of a ticket's pull request, not of the module's own.
      if (request.checkout.ticketId === null || after.dirty === null) return "cannot_tell";
      return doneIf(after.pullRequestUrl !== null && after.pullRequestUrl !== before.pullRequestUrl);
    case "prepareMerge": return "cannot_tell";
    case "merge": return mergeVerdict(request, before, after);
    case "finishMerge":
    case "abortMerge":
      // The recovery query drops settled conflicts. Absence alone cannot tell
      // Finish from Abort. A retry by merge id returns the recorded outcome.
      if (after.merge?.id !== request.mergeId) return "cannot_tell";
      switch (after.merge.outcome) {
        case "conflicted": return "not_done";
        case "merged":
        case "aborted": return after.merge.outcome;
        default: return "cannot_tell";
      }
    case "createWorktree":
      // Nothing here says whether its folder is trusted as well.
      if (after.worktree === null) return "cannot_tell";
      return after.worktree === "worktree" ? "half_done" : "not_done";
    case "discardWorktree":
    case "cleanUpWorktree":
      return after.worktree === null ? "cannot_tell" : doneIf(after.worktree !== "worktree");
  }
}

function mergeVerdict(
  { destination, destinationCommit }: Extract<GitRequest, { action: "merge" }>,
  before: GitFacts,
  after: GitFacts,
): GitVerdict {
  if (after.merge?.outcome === "conflicted" && after.merge.id !== before.merge?.id) return "conflicted";
  if (destination === after.base && after.ahead === 0 && before.ahead !== 0) return "done";
  // Moved, but maybe by somebody else.
  return after.destinationCommit === destinationCommit ? "not_done" : "cannot_tell";
}
