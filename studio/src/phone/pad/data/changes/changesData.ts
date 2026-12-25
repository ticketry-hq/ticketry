/** The checkouts of a module, what changed in them, and what Git may do about it. */
import type { Loaded } from "../../../data/phoneData";
import type { GitActionName } from "./gitAction";
import type { GitWork } from "./gitWork";

/** One folder on the Mac: a ticket's worktree, or with no ticket the module's own. */
export interface CheckoutRef {
  readonly moduleId: string;
  readonly ticketId: string | null;
}

export const checkoutKey = ({ moduleId, ticketId }: CheckoutRef) => ticketId ?? moduleId;

export interface Checkout {
  /** Null for the module's own folder. */
  readonly ticketId: string | null;
  readonly name: string;
  readonly branch: string | null;
}

export interface ChangedFile {
  readonly path: string;
  readonly previousPath: string | null;
  readonly status: string;
  readonly insertions: number | null;
  readonly deletions: number | null;
}

export interface PullRequest {
  readonly url: string | null;
  /** “Merge conflicts”. */
  readonly state: string;
  readonly detail: string | null;
}

export interface CheckoutChanges {
  /** Why there is nothing to read, in the Mac's words; null when it is all here. */
  readonly unavailable: string | null;
  /** Of the module's own folder; a worktree names its branch itself. */
  readonly branch: string | null;
  /** Where a pull request goes, when the Mac says so here. */
  readonly base: string | null;
  /** “Compared with main”. */
  readonly comparedWith: string | null;
  readonly commits: number;
  readonly dirty: boolean;
  readonly unpushed: number;
  readonly files: readonly ChangedFile[];
  readonly insertions: number;
  readonly deletions: number;
  /** The Mac stopped counting: there are more files than these. */
  readonly truncated: boolean;
  readonly pullRequest: PullRequest | null;
  /** What the Mac allows now, in the order one would do it. */
  readonly offers: readonly GitActionName[];
  /** Why it does not allow the rest, in its own words. */
  readonly reasons: readonly string[];
}

export interface Worktree {
  readonly kind: "worktree" | "none" | "no_repo";
  /** The ticket it was made for: a sub-ticket works in its story's. */
  readonly ownerId: string;
  readonly branch: string | null;
  readonly base: string | null;
  readonly folder: string | null;
  readonly dirty: boolean;
  /** Commits the branch it was cut from does not have. */
  readonly ahead: number;
  /** Made by T3 Code, which also takes it away. */
  readonly fromT3Code: boolean;
  readonly reason: string | null;
}

export interface MergePreview {
  readonly source: string;
  readonly sourceCommit: string | null;
  readonly destination: string | null;
  readonly destinationCommit: string | null;
  readonly folder: string | null;
  /** Stands for exactly these two commits in this folder. */
  readonly token: string | null;
  readonly ready: boolean;
  readonly reason: string | null;
  /** The Mac cannot merge into that branch now, or cannot tell which one is meant. Another may do. */
  readonly tryAnother: boolean;
  /** Branches that are checked out somewhere, so that a merge can happen there. */
  readonly destinations: readonly string[];
}

export interface MergeConflict {
  readonly mergeId: string;
  readonly source: string;
  readonly destination: string;
  readonly folder: string;
  readonly files: readonly string[];
  readonly reason: string | null;
}

export interface FileDiff {
  readonly path: string;
  readonly binary: boolean;
  readonly truncated: boolean;
  readonly patch: string;
}

/** Something on the Mac that is read again whenever it may have changed. */
export interface Fresh<T> {
  readonly read: Loaded<T>;
  /** False from the moment it may be out of date until the Mac has said it again. */
  readonly current: boolean;
  /** Why the last reading failed, while an older one is still shown. */
  readonly problem: string | null;
  again(): void;
}

/**
 * Hooks, except for `git`. `stamp` is any text that changes when an agent in
 * that checkout stops or starts: what it says is then read again.
 */
export interface ChangesData {
  useCheckouts(moduleId: string): Fresh<readonly Checkout[]>;
  useChanges(checkout: CheckoutRef, stamp: string): Fresh<CheckoutChanges>;
  useWorktree(ticketId: string, stamp: string): Fresh<Worktree>;
  useDiff(checkout: CheckoutRef, path: string, stamp: string): Fresh<FileDiff>;
  /** With no `destination`, into the branch the worktree was cut from. */
  useMergePreview(ticketId: string, destination: string | null, stamp: string): Fresh<MergePreview>;
  /** Null when no merge of this ticket is waiting to be settled. */
  useConflict(ticketId: string, stamp: string): Fresh<MergeConflict | null>;
  readonly git: GitWork;
  /** Not a hook. Reads again whatever is on screen of any checkout: its files, the open diff and its Git state. */
  refresh(): void;
}
