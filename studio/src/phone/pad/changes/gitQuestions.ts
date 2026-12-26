import type { GitActionName } from "../data/changes/gitAction";

/** What a question about a checkout names. */
export interface AskedAbout {
  readonly branch: string | null;
  /** Where its work goes in the end. */
  readonly base: string | null;
  readonly folder: string | null;
  readonly dirty: boolean;
  /** Commits only this checkout has. */
  readonly ahead: number;
  readonly unpushed: number;
}

export interface GitQuestion {
  readonly title: string;
  readonly lines: readonly string[];
  readonly yes: string;
  readonly isDestructive?: true;
}

export const commits = (count: number) => (count === 1 ? "1 commit" : `${count} commits`);

/** These are sent without a question: a commit stays on the Mac, and a merge has its own sheet. */
export type AskedAction = Exclude<GitActionName, "commit" | "merge">;

export function gitQuestion(action: AskedAction, about: AskedAbout): GitQuestion {
  const branch = about.branch ?? "this branch";
  const base = about.base ?? "the main branch";
  const goesTo = `From ${branch} into ${base}, on GitHub.`;
  const pullRequest = [
    ...(about.unpushed > 0 ? [`${commits(about.unpushed)} will be pushed first.`] : []),
    ...(about.dirty ? ["Changes that are not committed stay out of it."] : []),
    "An agent on your Mac writes its title and text. This can take a few minutes.",
  ];
  switch (action) {
    case "push": return {
      title: `Push ${commits(about.unpushed)}?`,
      lines: [`They go to the branch ${branch} of the shared repository, where others can see them.`],
      yes: "Push",
    };
    case "createPullRequest": return {
      title: "Open a pull request?", lines: [goesTo, ...pullRequest], yes: "Open pull request",
    };
    case "replacePullRequest": return {
      title: "Open a new pull request?",
      lines: [goesTo, "The one before was closed without a merge.", ...pullRequest],
      yes: "Open new pull request",
    };
    case "followUpPullRequest": return {
      title: "Open a follow-up pull request?",
      lines: [goesTo, "The one before is merged. This one takes the newer commits.", ...pullRequest],
      yes: "Open follow-up",
    };
    case "prepareMerge": return {
      title: "Start an agent to prepare the merge?",
      lines: [
        "It works in this worktree until the pull request can be merged.",
        "It runs in a terminal on your Mac: here you see its status and can stop it.",
      ],
      yes: "Start agent",
    };
    case "finishMerge": return {
      title: "Finish the merge?",
      lines: [`Your Mac commits the resolved files to ${base}. It adds no others.`, `Folder: ${about.folder}`],
      yes: "Finish merge",
    };
    case "abortMerge": return {
      title: "Abort the merge?",
      lines: [`${base} goes back to how it was before. Work on the conflict is lost.`, `Folder: ${about.folder}`],
      yes: "Abort merge",
      isDestructive: true,
    };
    case "createWorktree": return {
      title: "Create a worktree?",
      lines: [
        "Your Mac makes a second copy of the module's folder, on a branch of its own. Agents on this ticket then work there.",
        "Do you trust that folder? Agents may read, change and run what is in it. It is cut from a folder you already trust.",
      ],
      yes: "Trust and create",
    };
    case "discardWorktree": return {
      title: "Discard this worktree?",
      lines: [
        `The folder and its branch ${branch} are deleted from your Mac.`,
        ...(about.dirty ? ["Changes that are not committed are lost."] : []),
        ...(about.ahead > 0 ? [`${commits(about.ahead)} that ${about.ahead === 1 ? "is" : "are"} not in ${base} will be lost.`] : []),
      ],
      yes: "Discard worktree",
      isDestructive: true,
    };
    case "cleanUpWorktree": return {
      title: "Remove this worktree?",
      lines: [
        `The folder and its branch ${branch} are deleted from your Mac.`,
        "The branch and the pull request on GitHub stay.",
      ],
      yes: "Remove worktree",
      isDestructive: true,
    };
  }
}
