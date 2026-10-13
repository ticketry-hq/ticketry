import { execFileSync } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";
import { nativeGraphql } from "./persisted-facts.mjs";

export const git = (directory, ...args) => execFileSync("git", ["-C", directory, ...args], { encoding: "utf8" }).trim();

/** Only the harness-owned disposable module checkout is initialized. */
export function prepareMergeRepository(installation) {
  const directory = installation.workspaceDirectory;
  if (!existsSync(path.join(directory, ".git"))) {
    git(directory, "init", "--initial-branch=main");
    git(directory, "config", "user.name", "Desktop acceptance");
    git(directory, "config", "user.email", "desktop-acceptance@example.invalid");
    writeFileSync(path.join(directory, "acceptance-baseline.txt"), "Disposable desktop campaign fixture\n");
    git(directory, "add", "acceptance-baseline.txt");
    git(directory, "commit", "-m", "Desktop campaign baseline");
  }
  if (git(directory, "status", "--porcelain")) throw new Error("Disposable module checkout is dirty before the campaign");
  return git(directory, "rev-parse", "HEAD");
}

export async function mergeFacts(browser, children) {
  const data = await nativeGraphql(browser, `query DesktopCampaignMergeFacts($ids: [String!]!) {
    pipelines: stagePipelineRuns(filters: {issueId: {is_in: $ids}}, orderBy: {createdAt: DESC}) {
      nodes { id issueId status currentStepIndex pipelineSnapshot checkoutPath }
    }
    worktrees(filters: {taskId: {is_in: $ids}}) { nodes {taskId path status ephemeral} }
  }`, { ids: children.map((child) => child.id) });
  const runs = data.pipelines.nodes;
  const attempts = runs.length ? (await nativeGraphql(browser, `query DesktopCampaignMergeAttempts($ids: [String!]!) {
    attempts: stagePipelineStepAttempts(filters: {pipelineRunId: {is_in: $ids}, stepKind: {eq: "merge"}}) {
      nodes {id pipelineRunId attemptNumber status mergePhase requestedAt integratedRange}
    }
  }`, {ids: runs.map((run) => run.id)})).attempts.nodes : [];
  return { pipelines: runs, worktrees: data.worktrees.nodes, attempts };
}

export async function childWorktreeStatus(browser, child) {
  return (await nativeGraphql(browser, `query DesktopChildWorktree($id: String!) {
    status: worktree_status(task_id: $id) {kind path branch ephemeral checkout_present}
  }`, {id: child.id})).status;
}

export async function waitForFacts(browser, children, predicate, message) {
  let facts;
  await browser.waitUntil(async () => {
    facts = await mergeFacts(browser, children);
    return predicate(facts);
  }, {timeout: 90_000, interval: 250, timeoutMsg: message});
  return facts;
}
