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

/** One thing the person asked Git for, with all the Mac needs to know. */
export type GitRequest = { readonly checkout: CheckoutRef } & (
  | { readonly action: Exclude<GitActionName, "merge" | "finishMerge" | "abortMerge"> }
  | {
    readonly action: "merge";
    readonly destination: string;
    readonly destinationCommit: string;
    /** Stands for the preview the person confirmed. */
    readonly token: string;
  }
  | { readonly action: "finishMerge" | "abortMerge"; readonly mergeId: string }
);

export type RecoveryOutcome = "merged" | "aborted";

export type GitAnswer =
  | { readonly kind: "recovery"; readonly outcome: RecoveryOutcome }
  | { readonly kind: "done"; readonly conflicted?: boolean; readonly url?: string }
  /** The Mac said no, in its own words. */
  | { readonly kind: "refused"; readonly message: string; readonly code: string | null }
  /** It said nothing, and may be at it still. */
  | { readonly kind: "silence" };

/** What the Mac's state says about work it never answered for. */
export type GitVerdict =
  | RecoveryOutcome
  | "done"
  | "conflicted"
  | "not_done"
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
