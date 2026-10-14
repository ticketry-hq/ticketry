import { mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";
import { resolveEdition } from "../../scripts/edition-build-policy.mjs";
import { featureSuite } from "./featureSuite";
import { ExecutionGraphRunHoldingDocument, UpdateExecutionGraphRunDocument } from "../../src/features/execution/generated/graphRuns.documents";
import { TaskTerminalSessionsDocument } from "../../src/features/agents/terminal/generated/terminalSessions.documents";
import { PlanningGraphDocument } from "../../src/features/planning-graph/generated/planningGraph.documents";
import { SetWorkTrackerSubtreeRunDocument } from "../../src/features/workflows/generated/workflows.documents";
import { TransitionWorkTrackerWorkItemDocument, SetWorkTrackerBlockersDocument } from "../../src/features/work-items/generated/workItems.documents";
import { callMcpTool, cleanupWorkItemsFixture, fixture, names, openFeatureModule, seedProject } from "../work-items-migration-support";
import { createModule, selectModuleForProfile, createProject, createWorkItem, configureCodexDefault, getWorkflowCatalog, graphql, openWorkItem } from "../support";
import { prepareAgentProvider, agentStatus, waitForAgent, waitForAgentExit, terminateAgent } from "../agent-lifecycle-support";
import { releaseConversation } from "../conversation-support";
import { emptyVisit, reloadPlan, selectEpic, storyRow } from "../planning-module-support";
import { UpdateWorkTrackerWorkItemDetailsDocument } from "../../src/features/work-items/generated/workItems.documents";
import { documentSource } from "../../src/graphql-foundation/typedDocument";
import { refuseNext } from "../module-manager-support";
import { createRepository, discardWorktrees, git, removeRepository, worktreeStatus } from "../worktrees-and-changes-support";
import { emitMergeChanged, installMergeStatusFeed, mockModuleMergeQueue } from "../merge-status-support";
import { compactWorktrackerId, publicWorktrackerId } from "../../src/shared/api/generatedWorktracker";
import { runMcpCampaign } from "../graph-mcp-campaigns";
import { verifyMcpEmptyCampaigns } from "../graph-mcp-empty";
import { prepareGraphCampaignWorkflow } from "../graph-campaign-workflow";

/** The run's compiled edition; only core offers the parallel **Run subtree** control. */
const parallelSubtreeRuns = resolveEdition().edition === "core";
const unavailable = "Subtree execution is not available in this item's current state.";

/** Records each Graph Run create/update request's `executionMode` (null when omitted). */
function recordGraphRunModes(page: Page): Array<string | null> {
  const modes: Array<string | null> = [];
  page.on("request", incoming => {
    if (!incoming.url().endsWith("/graphql")) return;
    const body = incoming.postDataJSON();
    if (["CreateExecutionGraphRun", "UpdateExecutionGraphRun"].includes(body?.operationName)) modes.push(body.variables?.executionMode ?? null);
  });
  return modes;
}

/** Enables subtree runs for the Story type in the root's current state. */
async function enableStoryCampaign(request: APIRequestContext, rootStateId: string | null) {
  const catalog = await getWorkflowCatalog(request, fixture.project.id);
  const story = catalog.issue_types.nodes.find(type => type.id === fixture.storyType.id)!;
  await graphql(request, SetWorkTrackerSubtreeRunDocument, { issueTypeId: story.id, stateId: rootStateId!, workflowRevision: story.workflow_revision, enabled: true });
  return catalog;
}

/** A campaign-enabled Story whose only child is already finished. */
async function emptyFrontierCampaign(request: APIRequestContext, name: string) {
  const root = await createWorkItem(request, fixture.project.id, { name, parent_id: fixture.module.id, issue_type_id: fixture.storyType.id });
  expect(root.state_id, "the campaign root state").toBeTruthy();
  const catalog = await enableStoryCampaign(request, root.state_id);
  const done = catalog.states.nodes.find(state => state.group === "completed")!;
  const child = await createWorkItem(request, fixture.project.id, { name: "Independent live campaign child", parent_id: root.id, issue_type_id: fixture.implementationType.id });
  await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: child.id, targetStateId: catalog.states.nodes.find(state => state.name === "Review")!.id });
  await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: child.id, targetStateId: done.id });
  return root;
}

/** A campaign-enabled Story with one launchable child. */
async function liveCampaign(request: APIRequestContext, name: string) {
  const root = await createWorkItem(request, fixture.project.id, { name, parent_id: fixture.module.id, issue_type_id: fixture.storyType.id });
  const child = await createWorkItem(request, fixture.project.id, { name: "Independent live campaign child", parent_id: root.id, issue_type_id: fixture.implementationType.id });
  await enableStoryCampaign(request, root.state_id);
  return { root, child };
}

async function pressNormalRun(page: Page) {
  await page.getByRole("button", { name: "Open Settings" }).focus();
  await page.keyboard.press("Meta+Enter");
}

featureSuite("dependency-graph-runs", { isolation: "case" }, () => {
  test.beforeAll(async ({ request }) => {
    if (parallelSubtreeRuns) await prepareGraphCampaignWorkflow(request);
    await seedProject(request);
    await configureCodexDefault(request);
  });
  test.afterAll(cleanupWorkItemsFixture);

  test("shows the root module Merge queue in FIFO order and converges on status", { tag: ["@case-graph-merge-queue", "@edition-core"] }, async ({ page }) => {
    await installMergeStatusFeed(page);
    const controlled = await mockModuleMergeQueue(page, [fixture.hierarchyChild.id, fixture.blocker.id, fixture.hierarchyParent.id].map(compactWorktrackerId));
    await openFeatureModule(page, names.module);
    await openWorkItem(page, names.hierarchyParent);
    const queue = page.getByRole("region", { name: "Details" }).getByTestId("module-merge-queue");
    await expect(queue.getByRole("listitem")).toHaveText(["MERGE-700 · merging", "MERGE-701 · #1 in merge queue", "MERGE-702 · #2 in merge queue"]);
    controlled.advance();
    await emitMergeChanged(page, fixture.hierarchyChild.id);
    await expect(queue.getByRole("listitem")).toHaveText(["MERGE-701 · merging", "MERGE-702 · #1 in merge queue"]);
    await page.reload();
    await openWorkItem(page, names.hierarchyParent);
    await expect(queue.getByRole("listitem")).toHaveText(["MERGE-701 · merging", "MERGE-702 · #1 in merge queue"]);
    controlled.clear();
    await emitMergeChanged(page, fixture.hierarchyChild.id);
    await expect(queue).toContainText("No children waiting to merge.");
  });

  test("reads the persisted subtree and planning projection without launching work", { tag: "@case-graph-factual-planning" }, async ({ page, request }) => {
    await openFeatureModule(page, names.module);
    await openWorkItem(page, names.hierarchyParent);
    const before = await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id });
    const graph = await callMcpTool<{ root_id: string; nodes: Array<{ id: string; parent_id: string | null; blocked_by: string[] }> }>("get_dependency_graph", { root_task_id: fixture.hierarchyParent.id });
    expect(graph.root_id).toBe(fixture.hierarchyParent.id);
    expect(graph.nodes.map(node => node.id)).toContain(fixture.hierarchyChild.id);
    expect(graph.nodes.find(node => node.id === fixture.hierarchyChild.id)?.parent_id).toBe(fixture.hierarchyParent.id);
    const planning = await graphql(request, PlanningGraphDocument, { projectId: fixture.project.id });
    expect(planning.workItems.nodes.map(node => node.id)).toContain(fixture.hierarchyParent.id);
    expect(planning.modules.nodes.map(node => node.id)).toContain(fixture.module.id);
    expect(await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id })).toEqual(before);
    await page.reload();
    expect((await callMcpTool<{ nodes: Array<{ id: string }> }>("get_dependency_graph", { root_task_id: fixture.hierarchyParent.id })).nodes.map(node => node.id)).toContain(fixture.hierarchyChild.id);
    expect(await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id })).toEqual(before);
  });

  test("reports a childless factual graph and keeps disabled campaign controls harmless", { tag: "@case-graph-empty-disabled" }, async ({ page, request }) => {
    await openFeatureModule(page, names.module);
    await openWorkItem(page, names.hierarchyParent);
    const graph = await callMcpTool<{ error: string }>("get_dependency_graph", { root_task_id: fixture.blocker.id });
    expect(graph.error).toBe("graph_empty");
    const details = page.getByRole("region", { name: "Details" });
    const serial = details.getByRole("button", { name: "Run subtree serially", exact: true });
    await expect(serial).toBeDisabled();
    await expect(serial).toHaveAttribute("title", unavailable);
    const parallel = details.getByRole("button", { name: "Run subtree", exact: true });
    if (parallelSubtreeRuns) {
      await expect(parallel).toBeDisabled();
      await expect(parallel).toHaveAttribute("title", unavailable);
    } else {
      await expect(parallel).toHaveCount(0);
    }
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id })).graph_run_holding.nodes).toEqual([]);
  });

  test("recovers a refused serial campaign press and persists a serial empty frontier", { tag: "@case-graph-empty-recovery" }, async ({ page, request }) => {
    const root = await emptyFrontierCampaign(request, "Empty graph campaign");
    const requestedModes = recordGraphRunModes(page);
    await openFeatureModule(page, names.module);
    await openWorkItem(page, root.name);
    const details = page.getByRole("region", { name: "Details" });
    const serial = details.getByRole("button", { name: "Run subtree serially", exact: true });
    await expect(serial).toBeVisible();
    await expect(details.getByRole("button", { name: "Run subtree", exact: true })).toHaveCount(parallelSubtreeRuns ? 1 : 0);
    const restore = await refuseNext(page, "CreateExecutionGraphRun");
    await serial.click();
    await expect(page.getByRole("alert").filter({ hasText: "Serial subtree execution could not be started" })).toBeVisible();
    await restore();
    await serial.click();
    await expect.poll(async () => (await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("serial");
    await expect(page.getByRole("alert").filter({ hasText: "every remaining work item is finished, blocked, or already running." })).toBeVisible();
    expect(requestedModes).toEqual(["serial", "serial"]);
    await page.reload();
    await openWorkItem(page, root.name);
    await expect(page.getByRole("region", { name: "Details" }).getByRole("button", { name: "Run subtree serially", exact: true })).toBeVisible();
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("serial");
  });

  test("recovers a refused parallel campaign press and persists a parallel empty frontier", { tag: ["@case-graph-parallel-empty-recovery", "@edition-core"] }, async ({ page, request }) => {
    const root = await emptyFrontierCampaign(request, "Empty parallel campaign");
    const requestedModes = recordGraphRunModes(page);
    await openFeatureModule(page, names.module);
    await openWorkItem(page, root.name);
    const details = page.getByRole("region", { name: "Details" });
    const parallel = details.getByRole("button", { name: "Run subtree", exact: true });
    await expect(parallel).toBeVisible();
    const restore = await refuseNext(page, "CreateExecutionGraphRun");
    await parallel.click();
    await expect(page.getByRole("alert").filter({ hasText: "Subtree execution could not be started" })).toBeVisible();
    await restore();
    await parallel.click();
    await expect.poll(async () => (await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("parallel");
    await expect(page.getByRole("alert").filter({ hasText: "Subtree run started nothing" })).toBeVisible();
    expect(requestedModes).toEqual([null, null]);
    await page.reload();
    await openWorkItem(page, root.name);
    await expect(page.getByRole("region", { name: "Details" }).getByRole("button", { name: "Run subtree", exact: true })).toBeVisible();
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("parallel");
  });

  test("starts a serial subtree launch and restores its active run affordance", { tag: "@case-graph-serial-launch" }, async ({ page, request }) => {
    test.setTimeout(60_000);
    await prepareAgentProvider();
    const { root, child } = await liveCampaign(request, "Live graph campaign");
    const requestedModes = recordGraphRunModes(page);
    await openFeatureModule(page, names.module);
    await openWorkItem(page, root.name);
    const details = page.getByRole("region", { name: "Details" });
    const serial = details.getByRole("button", { name: "Run subtree serially", exact: true });
    await expect(serial).toBeVisible();
    await expect(details.getByRole("button", { name: "Run subtree", exact: true })).toHaveCount(parallelSubtreeRuns ? 1 : 0);
    if (parallelSubtreeRuns) {
      await expect(serial).not.toContainText("⌘");
      await serial.click();
    } else {
      // Pocock's serial action owns the normal-run shortcut and its hint.
      await expect(serial).toContainText("⌘");
      await pressNormalRun(page);
    }
    await expect(page.getByRole("status").filter({ hasText: "Serial subtree run started." })).toBeVisible();
    const first = await waitForAgent(request, fixture.project.id, child.id);
    await expect(details.getByRole("button", { name: "Open subtree run" })).toBeVisible();
    await expect(serial).toHaveCount(0);
    await page.reload();
    await openWorkItem(page, root.name);
    await expect(details.getByRole("button", { name: "Open subtree run" })).toBeVisible();
    await details.getByRole("button", { name: "Open subtree run" }).click();
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
    await expect(page.getByTestId("issue-name")).toContainText(child.name);
    // The accessible label includes the live-run badge; select the persisted root.
    await page.locator(`[role="treeitem"][data-task-id="${publicWorktrackerId(root.id)}"]`).click();
    await expect(page.getByTestId("issue-name")).toHaveText(root.name);
    await page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name: "Details", exact: true }).click();
    await releaseConversation(first.agent_run_id);
    await waitForAgentExit(request, child.id, first.agent_run_id);
    await expect(details.getByRole("button", { name: "Run subtree serially", exact: true })).toBeVisible();
    expect(requestedModes).toEqual(["serial"]);
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("serial");
  });

  test("starts a parallel subtree launch from the visible Run subtree control", { tag: ["@case-graph-parallel-launch", "@edition-core"] }, async ({ page, request }) => {
    test.setTimeout(60_000);
    await prepareAgentProvider();
    const { root, child } = await liveCampaign(request, "Live parallel campaign");
    const requestedModes = recordGraphRunModes(page);
    await openFeatureModule(page, names.module);
    await openWorkItem(page, root.name);
    const details = page.getByRole("region", { name: "Details" });
    const parallel = details.getByRole("button", { name: "Run subtree", exact: true });
    await expect(parallel).toBeVisible();
    await expect(parallel).toContainText("⌘");
    await expect(details.getByRole("button", { name: "Run subtree serially", exact: true })).toBeVisible();
    const parallelRequested = page.waitForResponse(response => response.url().endsWith("/graphql") && ["CreateExecutionGraphRun", "UpdateExecutionGraphRun"].includes(response.request().postDataJSON()?.operationName) && response.request().postDataJSON()?.variables?.executionMode == null);
    await parallel.click();
    await parallelRequested;
    await expect(page.getByRole("status").filter({ hasText: "Subtree run started." })).toBeVisible();
    const run = await waitForAgent(request, fixture.project.id, child.id);
    await expect(details.getByRole("button", { name: "Open subtree run" })).toBeVisible();
    expect(requestedModes).toEqual([null]);
    await releaseConversation(run.agent_run_id);
    await waitForAgentExit(request, child.id, run.agent_run_id);
    const status = await agentStatus(request, fixture.project.id);
    for (const live of status.agent_run_holdings.filter(holding => holding.task_id === child.id && holding.effective_state !== "exited")) await releaseConversation(live.agent_run_id);
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("parallel");
  });

  test("refuses an untrusted parallel module before creating child run worktrees", { tag: ["@case-graph-run-worktree-trust", "@edition-core"] }, async ({ page, request }) => {
    const folder = await createRepository("graph-untrusted");
    try {
      const catalog = await getWorkflowCatalog(request, fixture.project.id);
      const moduleType = catalog.issue_types.nodes.find(type => type.level === "module")!;
      const module = await createModule(request, fixture.project.id, { name: "Untrusted parallel module", issue_type_id: moduleType.id });
      await selectModuleForProfile(request, fixture.project.id, module.id, folder);
      const root = await createWorkItem(request, fixture.project.id, { name: "Untrusted parallel root", parent_id: module.id, issue_type_id: fixture.storyType.id });
      const children = await Promise.all(["A", "B"].map(name => createWorkItem(request, fixture.project.id, { name: `Untrusted parallel child ${name}`, parent_id: root.id, issue_type_id: fixture.implementationType.id })));
      await enableStoryCampaign(request, root.state_id);
      const before = await git(folder, "worktree", "list", "--porcelain");
      await openFeatureModule(page, module.name);
      await openWorkItem(page, root.name);
      await page.getByRole("region", { name: "Details" }).getByRole("button", { name: "Run subtree", exact: true }).click();
      await expect(page.getByRole("alert").filter({ hasText: "must trust the module folder" })).toBeVisible();
      expect(await git(folder, "worktree", "list", "--porcelain")).toBe(before);
      for (const child of children) expect((await worktreeStatus(request, child.id)).kind).toBe("none");
      await page.reload();
      await openWorkItem(page, root.name);
      for (const child of children) expect((await worktreeStatus(request, child.id)).kind).toBe("none");
    } finally {
      await removeRepository(folder);
    }
  });

  test("schedules direct children, holds the serial frontier and respects external blockers until Review", { tag: "@case-graph-frontier-blockers" }, async ({ page, request }) => {
    test.setTimeout(90_000);
    await prepareAgentProvider();
    const catalog = await getWorkflowCatalog(request, fixture.project.id);
    const root = await createWorkItem(request, fixture.project.id, { name: "Frontier campaign", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id });
    const first = await createWorkItem(request, fixture.project.id, { name: "Frontier first", parent_id: root.id, issue_type_id: fixture.implementationType.id });
    const next = await createWorkItem(request, fixture.project.id, { name: "Frontier next", parent_id: root.id, issue_type_id: fixture.implementationType.id });
    const blocked = await createWorkItem(request, fixture.project.id, { name: "Frontier blocked", parent_id: root.id, issue_type_id: fixture.implementationType.id });
    const external = await createWorkItem(request, fixture.project.id, { name: "External graph blocker", parent_id: fixture.module.id, issue_type_id: fixture.implementationType.id });
    const grandchild = await createWorkItem(request, fixture.project.id, { name: "Frontier grandchild", parent_id: first.id, issue_type_id: fixture.implementationType.id });
    await graphql(request, SetWorkTrackerBlockersDocument, { id: blocked.id, blockedByIds: [external.id] });
    const story = catalog.issue_types.nodes.find(type => type.id === fixture.storyType.id)!;
    await graphql(request, SetWorkTrackerSubtreeRunDocument, { issueTypeId: story.id, stateId: root.state_id!, workflowRevision: story.workflow_revision, enabled: true });
    await openFeatureModule(page, names.module);
    await openWorkItem(page, root.name);
    await page.getByRole("region", { name: "Details" }).getByRole("button", { name: "Run subtree serially", exact: true }).click();
    const firstRun = await waitForAgent(request, fixture.project.id, first.id);
    const before = await agentStatus(request, fixture.project.id);
    expect(before.agent_run_holdings.filter(run => [next.id, blocked.id, grandchild.id].includes(run.task_id ?? ""))).toEqual([]);
    const held = await graphql(request, UpdateExecutionGraphRunDocument, { rootId: root.id, executionMode: "serial" });
    expect(held.graph_run_result.launched).toEqual([]);
    const review = catalog.states.nodes.find(state => state.name === "Review")!;
    await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: first.id, targetStateId: review.id });
    await releaseConversation(firstRun.agent_run_id);
    await terminateAgent(request, firstRun.agent_run_id);
    const advanced = await graphql(request, UpdateExecutionGraphRunDocument, { rootId: root.id, executionMode: "serial" });
    expect([...advanced.graph_run_result.launched, ...(await agentStatus(request, fixture.project.id)).agent_run_holdings.map(run => run.task_id)]).toContain(next.id);
    const nextRun = await waitForAgent(request, fixture.project.id, next.id);
    expect((await agentStatus(request, fixture.project.id)).agent_run_holdings.filter(run => [blocked.id, grandchild.id].includes(run.task_id ?? ""))).toEqual([]);
    await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: external.id, targetStateId: review.id });
    await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: next.id, targetStateId: review.id });
    await releaseConversation(nextRun.agent_run_id);
    await terminateAgent(request, nextRun.agent_run_id);
    const released = await graphql(request, UpdateExecutionGraphRunDocument, { rootId: root.id, executionMode: "serial" });
    expect([...released.graph_run_result.launched, ...(await agentStatus(request, fixture.project.id)).agent_run_holdings.map(run => run.task_id)]).toContain(blocked.id);
    const blockedRun = await waitForAgent(request, fixture.project.id, blocked.id);
    expect((await agentStatus(request, fixture.project.id)).agent_run_holdings.filter(run => run.task_id === grandchild.id)).toEqual([]);
    const graph = await callMcpTool<{ nodes: Array<{ id: string }> }>("get_dependency_graph", { root_task_id: root.id });
    expect(graph.nodes.map(node => node.id)).toContain(grandchild.id);
    await releaseConversation(blockedRun.agent_run_id);
    await terminateAgent(request, blockedRun.agent_run_id);
    await page.reload();
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("serial");
  });

  test("claims every eligible direct child at once for a keyboard parallel launch", { tag: ["@case-graph-parallel-frontier", "@edition-core"] }, async ({ page, request }) => {
    test.setTimeout(60_000);
    await prepareAgentProvider();
    const folder = await createRepository("parallel-frontier");
    const children: string[] = [];
    const runs: string[] = [];
    try {
      // Provider configuration belongs to this runner-owned disposable profile.
      const providerHome = process.env.CODEX_HOME!;
      expect(providerHome).toContain(process.env.TICKETRY_E2E_DATA_DIR!);
      await mkdir(providerHome, { recursive: true });
      const trustFile = join(providerHome, "config.toml");
      const previous = await readFile(trustFile, "utf8").catch(() => "");
      await writeFile(trustFile, `${previous}\n[projects.${JSON.stringify(await realpath(folder))}]\ntrust_level = "trusted"\n`);
      const catalog = await getWorkflowCatalog(request, fixture.project.id);
      const moduleType = catalog.issue_types.nodes.find(type => type.level === "module")!;
      const module = await createModule(request, fixture.project.id, { name: "Parallel Git module", issue_type_id: moduleType.id });
      await selectModuleForProfile(request, fixture.project.id, module.id, folder);
      const parallelRoot = await createWorkItem(request, fixture.project.id, { name: "Parallel frontier campaign", parent_id: module.id, issue_type_id: fixture.storyType.id });
      const parallelFirst = await createWorkItem(request, fixture.project.id, { name: "Parallel first", parent_id: parallelRoot.id, issue_type_id: fixture.implementationType.id });
      const parallelSecond = await createWorkItem(request, fixture.project.id, { name: "Parallel second", parent_id: parallelRoot.id, issue_type_id: fixture.implementationType.id });
      children.push(parallelFirst.id, parallelSecond.id);
      const committedHead = (await git(folder, "rev-parse", "HEAD")).trim();
      await writeFile(join(folder, "README.md"), "Uncommitted base change\n");
      await enableStoryCampaign(request, parallelRoot.state_id);
      await openFeatureModule(page, module.name);
      await openWorkItem(page, parallelRoot.name);
      await expect(page.getByRole("region", { name: "Details" }).getByRole("button", { name: "Run subtree", exact: true })).toBeEnabled();
      const keyboard = page.waitForResponse(response => response.url().endsWith("/graphql") && response.request().postDataJSON()?.operationName === "CreateExecutionGraphRun");
      await pressNormalRun(page);
      const parallelEnvelope = await (await keyboard).json();
      expect(parallelEnvelope.errors, JSON.stringify(parallelEnvelope)).toBeUndefined();
      expect(parallelEnvelope.data.graph_run_result.launched).toEqual(expect.arrayContaining(children));
      await expect(page.getByRole("status").filter({ hasText: "Base checkout has uncommitted changes; run worktrees contain committed changes only." })).toBeVisible();
      const parallelRuns = await Promise.all(children.map(child => waitForAgent(request, fixture.project.id, child)));
      runs.push(...parallelRuns.map(run => run.agent_run_id));
      expect(new Set(runs).size).toBe(2);
      const placements = await Promise.all(children.map(child => worktreeStatus(request, child)));
      expect(new Set(placements.map(status => status.path)).size).toBe(2);
      for (const status of placements) {
        expect(status.ephemeral).toBe(true);
        expect(status.is_shared).toBe(false);
        expect(status.base_branch).toBe("main");
        expect(status.base_commit).toBe(committedHead);
        expect(await readFile(join(status.path!, "README.md"), "utf8")).toBe("Ticketry browser E2E\n");
      }
      await page.reload();
      expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: parallelRoot.id })).graph_run_holding.nodes[0]?.execution_mode).toBe("parallel");
      for (let index = 0; index < children.length; index += 1) expect((await worktreeStatus(request, children[index]!)).path).toBe(placements[index]!.path);
    } finally {
      await Promise.all(runs.map(async (run, index) => {
        await releaseConversation(run);
        try {
          await waitForAgentExit(request, children[index]!, run);
        } finally {
          // Process exit precedes hosted cleanup settlement. Do not race its
          // cause-bound effect with a second, explicit termination identity.
          await expect.poll(async () => (await graphql(request, TaskTerminalSessionsDocument, {
            taskId: children[index]!, limit: 100,
          })).terminal_sessions.sessions.map(session => session.agent_run_id), { timeout: 25_000 }).not.toContain(run);
          await terminateAgent(request, run);
        }
      }));
      await discardWorktrees(request, children);
      await removeRepository(folder);
    }
  });

  test("executes enabled MCP campaigns and resets without duplicate active launches", { tag: "@case-graph-mcp-execute" }, async ({ page, request }) => {
    test.setTimeout(150_000);
    await runMcpCampaign(page, request);
  });

  test("executes enabled MCP empty roots and completed frontiers without launching work", { tag: "@case-graph-mcp-empty" }, async ({ page, request }) => {
    await verifyMcpEmptyCampaigns({ page, request });
  });

  test("reports the browser adapter's MCP execution and reset refusal without changing a campaign", { tag: "@case-graph-mcp-reset" }, async ({ page, request }) => {
    // The adapter's MCP runtime reaches the real campaign service, so leave the
    // Story binding's subtree-run door closed: both presses must stop there.

    await openFeatureModule(page, names.module);
    const before = await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id });
    const first = await callMcpTool<{ error: string }>("execute_dependency_graph", { root_task_id: fixture.hierarchyParent.id });
    expect(first.error).toBe("subtree_run_not_enabled");
    const reset = await callMcpTool<{ error: string }>("execute_dependency_graph", { root_task_id: fixture.hierarchyParent.id, reset: true });
    expect(reset.error).toBe("subtree_run_not_enabled");
    await page.reload();
    expect(await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id })).toEqual(before);
  });

  test("recovers a refused planning read and represents an empty project without arming execution", { tag: ["@case-graph-projection-empty-recovery", "@edition-core"] }, async ({ page, request }) => {
    const project = await createProject(request, { name: "Empty graph projection", slug: "EGP", description: "" });
    await openFeatureModule(page, names.module);
    const restore = await refuseNext(page, "PlanningGraph");
    const read = () => page.evaluate(async ({ query, projectId }) => {
      const response = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query, operationName: "PlanningGraph", variables: { projectId } }) });
      return response.json();
    }, { query: documentSource(PlanningGraphDocument), projectId: project.id });
    expect((await read()).errors[0].message).toBe("Injected PlanningGraph refusal");
    await restore();
    const recovered = await read();
    expect(recovered.errors).toBeUndefined();
    expect(recovered.data.workItems.nodes).toEqual([]);
    expect(recovered.data.modules.nodes).toEqual([]);
    await page.reload();
    expect((await graphql(request, PlanningGraphDocument, { projectId: project.id })).workItems.nodes).toEqual([]);
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: fixture.hierarchyParent.id })).graph_run_holding.nodes).toEqual([]);
  });

  test("shares authoritative planning records with the production Plan projection", { tag: ["@case-graph-apollo-projection", "@edition-core"] }, async ({ page, request }) => {
    const planning = { projectId: fixture.project.id, epic: fixture.module, stories: [fixture.parent, fixture.moving, fixture.blocker], prefix: "Graph projection" };
    await emptyVisit(page, planning, "Graph projection sprint");
    await selectEpic(page, planning.epic.name);
    const story = planning.stories[0]!;
    await expect(storyRow(page.getByTestId("plan-backlog"), story.name)).toBeVisible();
    await graphql(request, UpdateWorkTrackerWorkItemDetailsDocument, { id: story.id, name: "Graph projection renamed" });
    await page.reload();
    await reloadPlan(page, "Graph projection sprint", planning.epic.name);
    await expect(storyRow(page.getByTestId("plan-backlog"), "Graph projection renamed")).toBeVisible();
    const graph = await graphql(request, PlanningGraphDocument, { projectId: planning.projectId });
    expect(graph.workItems.nodes.find(row => row.id === story.id)?.name).toBe("Graph projection renamed");
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: story.id })).graph_run_holding.nodes).toEqual([]);
  });

});
