import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { resolveEdition } from "../scripts/edition-build-policy.mjs";
import { ExecutionGraphRunHoldingDocument } from "../src/features/execution/generated/graphRuns.documents";
import { TaskResumableTerminalSessionsDocument, TaskTerminalSessionsDocument } from "../src/features/agents/terminal/generated/terminalSessions.documents";
import { SetWorkTrackerSubtreeRunDocument } from "../src/features/workflows/generated/workflows.documents";
import { TransitionWorkTrackerWorkItemDocument } from "../src/features/work-items/generated/workItems.documents";
import { agentStatus } from "./agent-lifecycle-support";
import { createWorkItem, getWorkflowCatalog, graphql, openWorkItem } from "./support";
import { callMcpTool, fixture, names, openFeatureModule } from "./work-items-migration-support";

type McpExecution = { root_id: string; launched?: string[]; error?: string };
type McpGraph = { root_id: string; nodes: Array<{ id: string; parent_id: string | null; state: string }> };

/** Empty execution must not leave even an exited run or a retained terminal. */
async function expectNoExecution(request: APIRequestContext, taskIds: string[]) {
  const status = await agentStatus(request, fixture.project.id);
  expect(status.agent_run_holdings.filter(run => taskIds.includes(run.task_id ?? ""))).toEqual([]);
  for (const taskId of taskIds) {
    expect((await graphql(request, TaskResumableTerminalSessionsDocument, { taskId })).resumable_sessions).toEqual([]);
    expect((await graphql(request, TaskTerminalSessionsDocument, { taskId, limit: 25 })).terminal_sessions.sessions).toEqual([]);
  }
}

/** Real MCP presses distinguish a childless graph from an exhausted campaign. */
export async function verifyMcpEmptyCampaigns({ page, request }: { page: Page; request: APIRequestContext }) {
  const childless = await createWorkItem(request, fixture.project.id, {
    name: "MCP childless campaign", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id,
  });
  const catalog = await getWorkflowCatalog(request, fixture.project.id);
  const story = catalog.issue_types.nodes.find(type => type.id === fixture.storyType.id)!;
  await graphql(request, SetWorkTrackerSubtreeRunDocument, {
    issueTypeId: story.id, stateId: childless.state_id!, workflowRevision: story.workflow_revision, enabled: true,
  });
  await openFeatureModule(page, names.module);
  await openWorkItem(page, childless.name);
  for (const reset of [false, true]) {
    expect(await callMcpTool<McpExecution>("execute_dependency_graph", { root_task_id: childless.id, reset }))
      .toEqual({ root_id: childless.id, error: "graph_empty" });
    expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: childless.id })).graph_run_holding.nodes).toEqual([]);
    await expectNoExecution(request, [childless.id]);
  }
  await page.reload();
  expect((await callMcpTool<{ error: string }>("get_dependency_graph", { root_task_id: childless.id })).error).toBe("graph_empty");
  expect((await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: childless.id })).graph_run_holding.nodes).toEqual([]);
  await expectNoExecution(request, [childless.id]);

  const root = await createWorkItem(request, fixture.project.id, {
    name: "MCP completed frontier", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id,
  });
  const child = await createWorkItem(request, fixture.project.id, {
    name: "MCP completed child", parent_id: root.id, issue_type_id: fixture.implementationType.id,
  });
  const review = catalog.states.nodes.find(state => state.name === "Review")!;
  const done = catalog.states.nodes.find(state => state.group === "completed")!;
  await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: child.id, targetStateId: review.id });
  await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: child.id, targetStateId: done.id });
  const readGraph = () => callMcpTool<McpGraph>("get_dependency_graph", { root_task_id: root.id });
  const graph = await readGraph();
  expect(graph.root_id).toBe(root.id);
  expect(graph.nodes.map(node => node.id).sort()).toEqual([root.id, child.id].sort());
  expect(graph.nodes.find(node => node.id === child.id)).toMatchObject({ parent_id: root.id, state: done.name });
  const mode = resolveEdition().edition === "core" ? "parallel" : "serial";
  for (const reset of [false, true]) {
    expect(await callMcpTool<McpExecution>("execute_dependency_graph", { root_task_id: root.id, reset }))
      .toEqual({ root_id: root.id, launched: [], dirty_base_task_ids: [] });
    const holding = (await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).graph_run_holding.nodes;
    expect(holding).toHaveLength(1);
    expect(holding[0]).toMatchObject({ root_id: root.id, execution_mode: mode });
    expect(await readGraph()).toEqual(graph);
    await expectNoExecution(request, [root.id, child.id]);
  }
  const persisted = await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id });
  await page.reload();
  expect(await graphql(request, ExecutionGraphRunHoldingDocument, { rootId: root.id })).toEqual(persisted);
  expect(await readGraph()).toEqual(graph);
  await expectNoExecution(request, [root.id, child.id]);
}
