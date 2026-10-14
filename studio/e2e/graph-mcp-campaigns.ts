import { expect, type APIRequestContext, type Page } from "@playwright/test";
import type { TypedDocumentNode } from "@graphql-typed-document-node/core";
import { parse } from "graphql";
import { resolveEdition } from "../scripts/edition-build-policy.mjs";
import { TaskTerminalSessionsDocument } from "../src/features/agents/terminal/generated/terminalSessions.documents";
import { TransitionWorkTrackerWorkItemDocument } from "../src/features/work-items/generated/workItems.documents";
import { SetWorkTrackerSubtreeRunDocument } from "../src/features/workflows/generated/workflows.documents";
import { agentStatus, prepareAgentProvider, terminateAgent, waitForAgent, waitForAgentExit } from "./agent-lifecycle-support";
import { fixtureConversation, releaseConversation } from "./conversation-support";
import { createWorkItem, getWorkflowCatalog, graphql } from "./support";
import { callMcpTool, fixture, names, openFeatureModule } from "./work-items-migration-support";
import { cleanupRunWorktreeAgents, prepareRunWorktreeProvider } from "./run-worktree-support";

type CampaignHeader = { rootId: string; executionMode: string; createdAt: string; projectId: string; moduleId: string | null };
// Read the public generated model, including creation identity: updatedAt alone
// cannot distinguish a reset from another manual press.
const CampaignHeaderDocument = parse(`query McpCampaignHeader($rootId: String!) {
  graphRuns(filters: { rootId: { eq: $rootId } }) {
    nodes { rootId executionMode createdAt projectId moduleId }
  }
}`) as TypedDocumentNode<{ graphRuns: { nodes: CampaignHeader[] } }, { rootId: string }>;

type ExecutionResult = { root_id: string; launched: string[]; error?: string };
type FactualGraph = { root_id: string; nodes: Array<{ id: string; parent_id: string | null; state: string; blocked_by: string[] }> };

/** Exercise the production socket MCP campaign entry point with real providers. */
export async function runMcpCampaign(page: Page, request: APIRequestContext) {
  await prepareAgentProvider();
  if (resolveEdition().edition === "core") await prepareRunWorktreeProvider(fixture.folder);
  const catalog = await getWorkflowCatalog(request, fixture.project.id);
  const root = await createWorkItem(request, fixture.project.id, { name: "Enabled MCP campaign", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id });
  const children = [];
  for (const suffix of ["first", "second"]) children.push(await createWorkItem(request, fixture.project.id, { name: `MCP campaign ${suffix}`, parent_id: root.id, issue_type_id: fixture.implementationType.id }));
  const story = catalog.issue_types.nodes.find(type => type.id === fixture.storyType.id)!;
  await graphql(request, SetWorkTrackerSubtreeRunDocument, { issueTypeId: story.id, stateId: root.state_id!, workflowRevision: story.workflow_revision, enabled: true });
  await openFeatureModule(page, names.module);
  const mode = resolveEdition().edition === "core" ? "parallel" : "serial";
  const expectedChildren = mode === "parallel" ? children : children.slice(0, 1);
  const childIds = children.map(child => child.id);
  const runsForChildren = async () => (await agentStatus(request, fixture.project.id)).agent_run_holdings.filter(run => childIds.includes(run.task_id ?? ""));
  const header = async () => (await graphql(request, CampaignHeaderDocument, { rootId: root.id })).graphRuns.nodes;
  const execute = (reset = false) => callMcpTool<ExecutionResult>("execute_dependency_graph", { root_task_id: root.id, ...(reset ? { reset: true } : {}) });

  try {
    expect(await header()).toEqual([]);
    const beforeGraph = await callMcpTool<FactualGraph>("get_dependency_graph", { root_task_id: root.id });
    expect(beforeGraph.nodes.filter(node => node.parent_id === root.id).map(node => node.id).sort()).toEqual([...childIds].sort());
    const first = await execute();
    expect(first).toEqual({ root_id: root.id, launched: expect.arrayContaining(expectedChildren.map(child => child.id)), dirty_base_task_ids: [] });
    expect(first.launched).toHaveLength(expectedChildren.length);
    const runs = await Promise.all(expectedChildren.map(child => waitForAgent(request, fixture.project.id, child.id)));
    expect(new Set(runs.map(run => run.agent_run_id)).size).toBe(expectedChildren.length);
    for (const run of runs) {
      const terminal = await graphql(request, TaskTerminalSessionsDocument, { taskId: run.task_id!, limit: 20 });
      expect(terminal.terminal_sessions.sessions.map(session => session.agent_run_id)).toEqual([run.agent_run_id]);
      await expect.poll(async () => (await fixtureConversation(run.agent_run_id))?.runId).toBe(run.agent_run_id);
    }
    const created = await header();
    expect(created).toEqual([{ rootId: root.id, executionMode: mode, createdAt: expect.any(String), projectId: fixture.project.id, moduleId: fixture.module.id }]);
    expect((await runsForChildren()).map(run => run.agent_run_id).sort()).toEqual(runs.map(run => run.agent_run_id).sort());

    // A repeated press holds serial live work and adopts parallel live work.
    expect(await execute()).toEqual({ root_id: root.id, launched: [], dirty_base_task_ids: [] });
    expect(await header()).toEqual(created);
    expect((await runsForChildren()).map(run => run.agent_run_id).sort()).toEqual(runs.map(run => run.agent_run_id).sort());

    // Reset recreates the campaign, but must leave active processes and terminal
    // identities intact instead of treating reset as cancellation or a relaunch.
    expect(await execute(true)).toEqual({ root_id: root.id, launched: [], dirty_base_task_ids: [] });
    const resetHeader = await header();
    expect(resetHeader).toHaveLength(1);
    expect(resetHeader[0]).toMatchObject({ rootId: root.id, executionMode: mode });
    expect(resetHeader[0]!.createdAt).not.toBe(created[0]!.createdAt);
    expect((await runsForChildren()).map(run => run.agent_run_id).sort()).toEqual(runs.map(run => run.agent_run_id).sort());
    for (const run of runs) {
      expect((await runsForChildren()).find(current => current.agent_run_id === run.agent_run_id)?.effective_state).toBe("working");
      const provider = await fixtureConversation(run.agent_run_id);
      expect(provider).toBeTruthy();
      expect(() => process.kill(provider!.pid, 0)).not.toThrow();
      expect((await graphql(request, TaskTerminalSessionsDocument, { taskId: run.task_id!, limit: 20 })).terminal_sessions.sessions.map(session => session.agent_run_id)).toEqual([run.agent_run_id]);
    }
    await page.reload();
    expect(await header()).toEqual(resetHeader);
    expect(await callMcpTool<FactualGraph>("get_dependency_graph", { root_task_id: root.id })).toEqual(beforeGraph);
  } finally {
    if (mode === "parallel") await cleanupRunWorktreeAgents(request, fixture.project.id, childIds);
    // Satisfy every child before ending processes so automatic reconciliation
    // cannot advance to the second serial child during cleanup.
    const review = catalog.states.nodes.find(state => state.name === "Review")!;
    for (const child of children) await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: child.id, targetStateId: review.id });
    for (const run of await runsForChildren()) {
      if (run.effective_state === "exited") continue;
      await releaseConversation(run.agent_run_id);
      await terminateAgent(request, run.agent_run_id);
      await waitForAgentExit(request, run.task_id!, run.agent_run_id);
    }
    for (const child of children) expect((await graphql(request, TaskTerminalSessionsDocument, { taskId: child.id, limit: 20 })).terminal_sessions.sessions).toEqual([]);
  }
}
