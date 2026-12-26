import type { CheckoutChanges, Worktree } from "../data/changes/changesData";
import type { AskedAbout } from "./gitQuestions";

export const askAbout = (changes: CheckoutChanges, worktree: Worktree | null): AskedAbout => ({
  branch: worktree?.branch ?? changes.branch,
  base: worktree?.base ?? changes.base,
  folder: worktree?.folder ?? null,
  dirty: changes.dirty,
  ahead: worktree?.ahead ?? changes.commits,
  unpushed: changes.unpushed,
});
