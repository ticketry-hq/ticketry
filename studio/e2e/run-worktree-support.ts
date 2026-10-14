import { mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, type APIRequestContext } from "@playwright/test";
import { CreateExecutionGraphRunDocument } from "../src/features/execution/generated/graphRuns.documents";
import { WorktreeRunRecoveryDocument } from "../src/features/agents/worktrees/generated/worktreeRunRecovery.documents";
import { WorktreeDiscardDocument } from "../src/features/agents/worktrees/generated/worktreeDiscard.documents";
import { SetWorkTrackerSubtreeRunDocument } from "../src/features/workflows/generated/workflows.documents";
import { agentStatus, waitForAgent, waitForAgentExit } from "./agent-lifecycle-support";
import { releaseConversation } from "./conversation-support";
import { configureCodexDefault, getWorkflowCatalog, graphql } from "./support";
import { createRepository, exists, removeRepository, worktreeStatus, type WorktreeFixture } from "./worktrees-and-changes-support";

/** Set up only the owning disposable profile's provider and trusted Git base. */
export async function prepareRunWorktreeProvider(folder: string) {
  // Releasing a running pipeline agent without completing its step starts a
  // retry. Exhaust the three public failure reports while this session is live
  // so teardown can await provider exit without spawning another run.
  await writeFile(join(process.env.TICKETRY_E2E_PROVIDER_DIR!, "agent-control.json"), JSON.stringify({
    mode: "success",
    signalCalls: [0, 1].map(index => ({
      signal: `pipeline-${index}`,
      calls: [{ name: "complete_pipeline_step", arguments: { success: true, summary: `Browser integration step ${index}` } }],
    })),
    calls: Array.from({ length: 3 }, () => ({ name: "complete_pipeline_step", arguments: { success: false, summary: "Browser fixture teardown" } })),
  }));
  const providerHome = process.env.CODEX_HOME!;
  expect(providerHome).toContain(process.env.TICKETRY_E2E_DATA_DIR!);
  await mkdir(providerHome, { recursive: true });
  const trustFile = join(providerHome, "config.toml");
  const previous = await readFile(trustFile, "utf8").catch(() => "");
  await writeFile(trustFile, `${previous}\n[projects.${JSON.stringify(await realpath(folder))}]\ntrust_level = "trusted"\n`);
}

/** Hold pipeline agents before ending them, then discard only their owned test checkouts. */
export async function cleanupRunWorktreeAgents(request: APIRequestContext, projectId: string, childIds: string[]) {
  const holdings = (await agentStatus(request, projectId)).agent_run_holdings;
  for (const childId of childIds) {
    const runId = holdings.find(holding => holding.task_id === childId)?.agent_run_id;
    if (!runId) continue;
    const status = await worktreeStatus(request, childId);
    await releaseConversation(runId);
    if (status.ephemeral && status.path && status.state !== "integrated") {
      await expect.poll(async () => (await graphql(request, WorktreeRunRecoveryDocument, {
        taskId: childId.replaceAll("-", ""), checkoutPath: status.path!,
      })).stagePipelineRuns.nodes[0]?.status, { timeout: 25_000 }).toBe("held");
    }
    await waitForAgentExit(request, childId, runId);
  }
  for (const childId of childIds) {
    const status = await worktreeStatus(request, childId);
    if (status.kind !== "worktree") continue;
    await graphql(request, WorktreeDiscardDocument, { taskId: childId, operationId: crypto.randomUUID() });
    expect((await worktreeStatus(request, childId)).kind).toBe("none");
    if (status.path) expect(await exists(status.path)).toBe(false);
  }
}

/** Complete real pipeline steps through the launched provider's credentialed bridge.
 * Keeping its PTY live deliberately prevents integrated-checkout cleanup. */
export async function integrateRunWorktree(request: APIRequestContext, projectId: string, taskId: string) {
  const holding = (await agentStatus(request, projectId)).agent_run_holdings.find(row => row.task_id === taskId)!;
  const root = process.env.TICKETRY_E2E_PROVIDER_DIR!;
  const status = await worktreeStatus(request, taskId);
  for (const index of [0, 1]) {
    await writeFile(join(root, `${holding.agent_run_id}.pipeline-${index}`), "complete");
    await expect.poll(async () => {
      const log = await readFile(join(root, `${holding.agent_run_id}.calls.log`), "utf8").catch(() => "");
      return log.trim().split("\n").filter(Boolean).length;
    }, { timeout: 25_000 }).toBe(index + 1);
    const calls = (await readFile(join(root, `${holding.agent_run_id}.calls.log`), "utf8")).trim().split("\n").map(line => JSON.parse(line));
    expect(calls[index].response.result.structuredContent.ok).toBe(true);
    if (index === 0) {
      await expect.poll(async () => (await graphql(request, WorktreeRunRecoveryDocument, {
        taskId: taskId.replaceAll("-", ""), checkoutPath: status.path!,
      })).stagePipelineRuns.nodes[0]?.currentStepIndex).toBe(1);
    }
  }
}

/** A real parallel launch in the runner's disposable profile owns the child checkout. */
export async function runWorktreeFixture(request: APIRequestContext, fixture: WorktreeFixture, moduleName: string) {
  await configureCodexDefault(request);
  const folder = await createRepository("run-worktree-details");
  const childIds: string[] = [];
  const cleanup = async () => {
    await cleanupRunWorktreeAgents(request, fixture.projectId, childIds);
    await removeRepository(folder);
  };
  try {
    await prepareRunWorktreeProvider(folder);
    const module = await fixture.module(moduleName, folder, request);
    const root = await fixture.story("Recognisable parallel campaign", module.id, fixture.storyTypeId, request);
    const child = await fixture.story("Recognisable run child", root.id, fixture.implementationTypeId, request);
    childIds.push(child.id);
    const sibling = await fixture.story("Parallel placement sibling", root.id, fixture.implementationTypeId, request);
    childIds.push(sibling.id);
    const catalog = await getWorkflowCatalog(request, fixture.projectId);
    const story = catalog.issue_types.nodes.find(type => type.id === fixture.storyTypeId)!;
    await graphql(request, SetWorkTrackerSubtreeRunDocument, {
      issueTypeId: story.id, stateId: root.state_id!, workflowRevision: story.workflow_revision, enabled: true,
    });
    const created = await graphql(request, CreateExecutionGraphRunDocument, { rootId: root.id, executionMode: "parallel" });
    expect(created.graph_run_result.launched).toEqual(expect.arrayContaining(childIds));
    await Promise.all(childIds.map(childId => waitForAgent(request, fixture.projectId, childId)));
    return { module, child, cleanup };
  } catch (error) {
    try { await cleanup(); }
    catch (cleanupError) { throw new AggregateError([error, cleanupError], "Run worktree fixture failed and cleanup also failed"); }
    throw error;
  }
}
