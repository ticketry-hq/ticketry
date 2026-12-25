import type { GitActionName } from "../data/changes/gitAction";
import type { WorkState } from "../data/changes/gitWork";

interface Words {
  readonly doing: string;
  readonly done: string;
  /** Completes “Your Mac did not …”. */
  readonly task: string;
}

const PULL_REQUEST: Words = {
  doing: "Opening the pull request…", done: "The pull request is open.", task: "open the pull request",
};

const WORDS: Record<GitActionName, Words> = {
  commit: { doing: "Committing. An agent writes the message, which can take a minute or two.", done: "Committed.", task: "commit" },
  push: { doing: "Pushing…", done: "Pushed.", task: "push" },
  createPullRequest: PULL_REQUEST,
  replacePullRequest: PULL_REQUEST,
  followUpPullRequest: PULL_REQUEST,
  prepareMerge: { doing: "Starting the agent…", done: "The agent started.", task: "start the agent" },
  merge: { doing: "Merging…", done: "Merged.", task: "merge" },
  finishMerge: { doing: "Finishing the merge…", done: "The merge is finished.", task: "finish the merge" },
  abortMerge: { doing: "Aborting the merge…", done: "The merge was aborted.", task: "abort the merge" },
  createWorktree: { doing: "Creating the worktree…", done: "The worktree is ready.", task: "create the worktree" },
  discardWorktree: { doing: "Discarding the worktree…", done: "The worktree is gone.", task: "discard the worktree" },
  cleanUpWorktree: { doing: "Removing the worktree…", done: "The worktree is gone.", task: "remove the worktree" },
};

const OUT_OF_DATE = {
  merge: "Nothing was merged. The branches changed after you looked, so look at the merge again.",
  discard: "Nothing was discarded. The worktree changed after you looked, so read again what would be lost.",
};

/** One plain sentence or two on where a piece of Git work stands. */
export function gitWorkText(work: WorkState): string {
  const { action } = work.request;
  const { doing, done, task } = WORDS[action];
  switch (work.step) {
    case "running": return doing;
    case "checking": return "Checking what happened. Your Mac did not answer in time.";
    case "not_done": return `Your Mac did not ${task} yet. It may still be working on it.`;
    case "cannot_tell":
      return work.mayRetry
        ? `Your Mac cannot say whether it did ${task}. Trying again does nothing twice.`
        : "Your Mac cannot say whether the pull request was opened, and a second try could open another one. Look on GitHub first.";
    case "untrusted": return `The worktree is ready, but not every agent may work in it yet. ${work.message}`;
    case "refused":
      return work.outOfDate
        ? OUT_OF_DATE[action === "discardWorktree" ? "discard" : "merge"]
        : `Your Mac did not ${task}. ${work.message}`;
    case "done":
      if (work.conflicted) return "The merge stopped at a conflict. Nothing is merged until it is resolved.";
      return work.request.action === "merge" ? `Merged into ${work.request.destination}. The ticket stays where it is.` : done;
  }
}
