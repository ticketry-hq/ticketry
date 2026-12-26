import type { CheckoutRef } from "./changesData";

export type GitActionName =
  | "commit"
  | "push"
  | "createPullRequest"
  | "replacePullRequest"
  | "followUpPullRequest"
  | "prepareMerge"
  | "merge"
  | "finishMerge"
  | "abortMerge"
  | "createWorktree"
  | "discardWorktree"
  | "cleanUpWorktree";

/** What goes with a worktree when it is discarded. */
export interface WorktreeLoss {
  /** Changes that are not committed. */
  readonly dirty: boolean;
  /** Commits that are nowhere else. */
  readonly ahead: number;
}

export const isSameLoss = (one: WorktreeLoss, other: WorktreeLoss) =>
  one.dirty === other.dirty && one.ahead === other.ahead;

/** Said when what the person confirmed is no longer what would happen. Nothing was done then. */
export const OUT_OF_DATE_CODES: ReadonlySet<string> = new Set([
  "worktree_merge_preview_stale", "worktree_loss_changed",
]);

/** The answer to a discard whose loss is not the one that was confirmed. */
export const LOSS_CHANGED: GitAnswer = {
  kind: "refused", message: "The worktree changed after you looked.", code: "worktree_loss_changed",
};

/** One thing the person asked Git for, with all the Mac needs to know. */
export type GitRequest = { readonly checkout: CheckoutRef } & (
  | { readonly action: Exclude<GitActionName, "merge" | "finishMerge" | "abortMerge" | "discardWorktree"> }
  | {
    readonly action: "merge";
    readonly destination: string;
    readonly destinationCommit: string;
    /** Stands for the preview the person confirmed. */
    readonly token: string;
  }
  /** `confirmed` is the loss the person was told of. */
  | { readonly action: "discardWorktree"; readonly confirmed: WorktreeLoss }
  | { readonly action: "finishMerge" | "abortMerge"; readonly mergeId: string }
);

export type RecoveryOutcome = "merged" | "aborted";

export type GitAnswer =
  | { readonly kind: "recovery"; readonly outcome: RecoveryOutcome }
  | { readonly kind: "done"; readonly conflicted?: boolean; readonly url?: string }
  /** The Mac said no, in its own words. */
  | { readonly kind: "refused"; readonly message: string; readonly code: string | null }
  /** The worktree is made, but an agent may not work in it yet. */
  | { readonly kind: "untrusted"; readonly message: string }
  /** It said nothing, and may be at it still. */
  | { readonly kind: "silence" };

/** What the Mac's state says about work it never answered for. */
export type GitVerdict =
  | RecoveryOutcome
  | "done"
  | "conflicted"
  | "not_done"
  /** What shows is there, and asking again does the rest. */
  | "half_done"
  /** Its state looks the same either way. */
  | "cannot_tell";

/**
 * Whether asking again under the same operation id can do nothing twice. The
 * Mac records merges and worktrees by that id, starts one agent for it, and
 * finds nothing left to commit, push or open a second time. For the module's
 * own pull request it keeps neither the id nor the address, so a repeat could
 * open another one.
 */
export const isSafeToRepeat = ({ action, checkout }: GitRequest) =>
  !(action === "createPullRequest" && checkout.ticketId === null);
