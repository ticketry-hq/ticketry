/** The checkouts of the demo Mac, one arrangement for each thing Changes can show. */
import { demoId } from "../../../demo/demoTickets";
import type { CheckoutChanges, MergeConflict, MergePreview, Worktree } from "../../data/changes/changesData";
import { DEMO_FILES, DEMO_ODD_FILES } from "./demoDiffs";

export type ChangesSituation =
  /** The usual one: an agent left work that is not committed yet. */
  | "uncommitted"
  | "ready"
  | "choose-branch"
  | "pull-request"
  | "merged-pull-request"
  | "conflict"
  | "resolved"
  | "merge-conflicts"
  | "odd-files"
  | "nothing-changed"
  | "no-worktree"
  | "unreadable"
  /** It has no worktree, and Codex refuses to trust a new one until asked twice. */
  | "untrusted-worktree"
  /** The preview on screen is out of date when Merge is pressed. */
  | "moved-meanwhile"
  | "push-refused"
  /** The Mac does not answer; it did the work, did not do it, or cannot say. */
  | "silent-done"
  | "silent-not-done"
  | "never-answers";

export interface DemoCheckout {
  readonly changes: CheckoutChanges;
  readonly worktree: Worktree;
  readonly preview: MergePreview;
  readonly conflict: MergeConflict | null;
}

const FOLDER = "/Users/sample/Projects/recipes";
export const DEMO_STORY = demoId(949);

const total = (field: "insertions" | "deletions", files = DEMO_FILES) =>
  files.reduce((sum, file) => sum + (file[field] ?? 0), 0);

const NO_CHANGES: CheckoutChanges = {
  unavailable: null, branch: null, base: null, comparedWith: null,
  commits: 0, dirty: false, unpushed: 0,
  files: [], insertions: 0, deletions: 0, truncated: false,
  pullRequest: null, offers: [], reasons: [],
};

const changed = (over: Partial<CheckoutChanges>, files = DEMO_FILES): CheckoutChanges => ({
  ...NO_CHANGES, commits: 4, unpushed: 4, files,
  insertions: total("insertions", files), deletions: total("deletions", files), ...over,
});

const WORKTREE: Worktree = {
  kind: "worktree", ownerId: DEMO_STORY, branch: "wt/TKT-949-searchable-cookbook-picker", base: "main",
  folder: `${FOLDER}-worktrees/TKT-949`, dirty: false, ahead: 4, fromT3Code: false, reason: null,
};

const PREVIEW: MergePreview = {
  source: WORKTREE.branch!, sourceCommit: "9d0e4f7c2ab81544f1c0a4f6b2f1d3e5a7c9b0d1",
  destination: "main", destinationCommit: "3f2a1bc88d1e4f60b7a92c5d4e3f2a1b0c9d8e7f",
  folder: FOLDER, token: "preview-1", ready: true, reason: null, tryAnother: false,
  destinations: ["main", "autumn-menu"],
};

const blocked = (reason: string): MergePreview => ({
  ...PREVIEW, sourceCommit: null, destinationCommit: null, token: null, ready: false, reason,
});

const CONFLICT: MergeConflict = {
  mergeId: "merge-1", source: PREVIEW.source, destination: "main", folder: FOLDER,
  files: ["src/cookbooks/CookbookPicker.tsx", "docs/cookbooks.md"], reason: null,
};

const MERGING = blocked("Finish or abort the Git operation in the destination checkout, then retry.");
const DIRTY = blocked("Commit or discard the task worktree's uncommitted changes, then retry.");

export const NO_WORKTREE: Worktree = {
  ...WORKTREE, kind: "none", branch: null, folder: null, ahead: 0,
};

export const cleanCheckout: DemoCheckout = {
  changes: changed({ offers: ["push", "createPullRequest"] }),
  worktree: WORKTREE, preview: PREVIEW, conflict: null,
};

export const conflictedCheckout: DemoCheckout = { ...cleanCheckout, preview: MERGING, conflict: CONFLICT };

const ARRANGEMENTS: Partial<Record<ChangesSituation, DemoCheckout>> = {
  uncommitted: {
    ...cleanCheckout,
    changes: changed({ dirty: true, offers: ["commit", "push", "createPullRequest"] }),
    worktree: { ...WORKTREE, dirty: true }, preview: DIRTY,
  },
  "choose-branch": {
    ...cleanCheckout,
    preview: {
      ...blocked("The recorded origin branch no longer exists locally. Choose a local branch as the merge destination."),
      destination: null, folder: null, tryAnother: true,
    },
  },
  "pull-request": {
    ...cleanCheckout,
    changes: changed({
      unpushed: 0, offers: ["prepareMerge"],
      pullRequest: { url: "https://example.com/pull/12", state: "Merge conflicts", detail: "The branch cannot be merged as it is." },
    }),
  },
  "merged-pull-request": {
    ...cleanCheckout,
    changes: changed({
      unpushed: 0, offers: ["cleanUpWorktree"],
      pullRequest: { url: "https://example.com/pull/12", state: "Merged", detail: null },
      reasons: ["The pull request is merged. The local worktree can be removed."],
    }),
  },
  conflict: conflictedCheckout,
  resolved: { ...conflictedCheckout, conflict: { ...CONFLICT, files: [] } },
  "odd-files": { ...cleanCheckout, changes: changed({ truncated: true }, [...DEMO_ODD_FILES, ...DEMO_FILES]) },
  "nothing-changed": { ...cleanCheckout, changes: NO_CHANGES, worktree: { ...WORKTREE, ahead: 0 } },
  "no-worktree": { changes: NO_CHANGES, worktree: NO_WORKTREE, preview: PREVIEW, conflict: null },
  "untrusted-worktree": { changes: NO_CHANGES, worktree: NO_WORKTREE, preview: PREVIEW, conflict: null },
};

export const demoCheckout = (situation: ChangesSituation): DemoCheckout =>
  ARRANGEMENTS[situation] ?? cleanCheckout;

/** The module's own folder. */
export const moduleCheckout: CheckoutChanges = {
  ...changed({ dirty: true, unpushed: 0, commits: 0, offers: ["commit"] }, DEMO_FILES.slice(2)),
  branch: "main", base: "main", comparedWith: "Compared with origin/main",
};
