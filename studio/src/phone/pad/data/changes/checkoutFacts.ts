/** What the Mac reports of a checkout, in the shape and words the screens use. */
import { pullRequestStateLabel } from "../../../../features/agents/worktrees/changes/PullRequestStatus";
import type { WorktreeChangesQuery } from "../../../../features/agents/worktrees/generated/worktreeChanges.documents";
import type { WorktreeMergePreviewQuery } from "../../../../features/agents/worktrees/generated/worktreeMergePreview.documents";
import type { WorktreeMergeRecoveryQuery } from "../../../../features/agents/worktrees/generated/worktreeMergeRecovery.documents";
import type { WorktreeStatusQuery } from "../../../../features/agents/worktrees/generated/worktreeStatus.documents";
import { publicWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import type { ChangedFile, CheckoutChanges, MergeConflict, MergePreview, PullRequest, Worktree } from "./changesData";
import type { PhoneModuleCheckoutQuery } from "./generated/phoneModuleCheckout.documents";
import type { GitActionName } from "./gitAction";

type TaskFacts = WorktreeChangesQuery["worktree_changes"];
type ModuleFacts = PhoneModuleCheckoutQuery["module_version_control"]["checkout"];

const changedFiles = (files: TaskFacts["files"] | ModuleFacts["files"]): ChangedFile[] =>
  files.map((file) => ({
    path: file.path,
    previousPath: file.previous_path ?? null,
    status: file.status,
    insertions: file.binary ? null : file.insertions ?? null,
    deletions: file.binary ? null : file.deletions ?? null,
  }));

const given = (reasons: readonly (string | null | undefined)[]) =>
  [...new Set(reasons.filter((reason): reason is string => Boolean(reason)))];

function pullRequestOf(facts: TaskFacts): PullRequest | null {
  const { pull_request: request } = facts;
  if (!request || request.state === "none") {
    return facts.pull_request_url
      ? { url: facts.pull_request_url, state: "Pull request open", detail: null }
      : null;
  }
  return {
    url: request.url ?? facts.pull_request_url ?? null,
    state: pullRequestStateLabel(request.state),
    detail: request.state === "wrong_base" && request.target_branch
      ? `It goes to ${request.target_branch}, not to the branch this was cut from.`
      : request.post_merge_work
        ? "There are commits newer than the merged pull request."
        : request.reason ?? null,
  };
}

export function taskChanges(facts: TaskFacts): CheckoutChanges {
  const { pull_request: request, cleanup } = facts;
  const allowed: [GitActionName, boolean | undefined][] = [
    ["commit", facts.dirty],
    ["push", facts.unpushed_count > 0],
    ["createPullRequest", !facts.pull_request_url && facts.pull_request_creation_eligible],
    ["replacePullRequest", request?.replacement_eligible],
    ["followUpPullRequest", request?.follow_up_eligible],
    ["prepareMerge", request?.merge_preparation_eligible],
    ["cleanUpWorktree", cleanup?.eligible],
  ];
  return {
    unavailable: null,
    branch: null,
    base: null,
    comparedWith: null,
    commits: facts.committed_count,
    dirty: facts.dirty,
    unpushed: facts.unpushed_count,
    files: changedFiles(facts.files),
    insertions: facts.insertions,
    deletions: facts.deletions,
    truncated: facts.truncated,
    pullRequest: pullRequestOf(facts),
    offers: allowed.flatMap(([action, may]) => (may ? [action] : [])),
    reasons: given([
      facts.closure_failure && `Merged, but the ticket could not move to Done. ${facts.closure_failure.message}`,
      cleanup?.reason,
    ]),
  };
}

export function moduleChanges(facts: ModuleFacts): CheckoutChanges {
  const allowed: [GitActionName, boolean][] = [
    ["commit", facts.dirty ?? false],
    ["push", (facts.unpushed_count ?? 0) > 0],
    ["createPullRequest", facts.pull_request_creation_eligible],
  ];
  return {
    unavailable: facts.available ? null : facts.reason ?? "Your Mac cannot read this folder.",
    branch: facts.branch,
    base: facts.default_branch,
    comparedWith: facts.baseline && `Compared with ${facts.baseline}`,
    commits: facts.committed_count,
    dirty: facts.dirty ?? false,
    unpushed: facts.unpushed_count ?? 0,
    files: changedFiles(facts.files),
    insertions: facts.insertions,
    deletions: facts.deletions,
    truncated: facts.truncated,
    pullRequest: null,
    offers: facts.available ? allowed.flatMap(([action, may]) => (may ? [action] : [])) : [],
    reasons: given([facts.available ? facts.reason : null]),
  };
}

export const worktreeOf = (facts: WorktreeStatusQuery["worktree_status"]): Worktree => ({
  kind: facts.kind === "worktree" || facts.kind === "none" ? facts.kind : "no_repo",
  ownerId: publicWorktrackerId(facts.top_level_task_id),
  branch: facts.branch ?? null,
  base: facts.base_branch ?? null,
  folder: facts.path ?? null,
  dirty: facts.dirty ?? false,
  ahead: facts.ahead ?? 0,
  fromT3Code: facts.adopted_from_t3,
  reason: facts.reason ?? null,
});

export const mergePreviewOf = (facts: WorktreeMergePreviewQuery["worktree_merge_preview"]): MergePreview => ({
  source: facts.source_branch,
  sourceCommit: facts.source_commit ?? null,
  destination: facts.requires_destination_selection ? null : facts.destination_branch ?? null,
  destinationCommit: facts.destination_commit ?? null,
  folder: facts.requires_destination_selection ? null : facts.destination_checkout ?? null,
  token: facts.confirmation_token ?? null,
  ready: facts.ready,
  reason: facts.reason ?? null,
  tryAnother: facts.requires_destination_selection || (facts.blocker?.startsWith("destination_") ?? false),
  destinations: facts.destinations
    .filter(({ branch, checkout }) => checkout && branch !== facts.source_branch)
    .map(({ branch }) => branch),
});

/** Settled merges are the Mac's own bookkeeping: only a waiting one needs the person. */
export const conflictOf = (
  facts: WorktreeMergeRecoveryQuery["worktree_merge_recovery"],
): MergeConflict | null =>
  facts?.outcome === "conflicted"
    ? {
      mergeId: facts.operation_id,
      source: facts.source_branch,
      destination: facts.destination_branch,
      folder: facts.destination_checkout,
      files: facts.unmerged_paths.map(({ path }) => path),
      reason: facts.reason ?? null,
    }
    : null;
