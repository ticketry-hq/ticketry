import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, type APIRequestContext, type Page, type Route } from "@playwright/test";
import { ModuleManagerArchivedModulesDocument } from "../src/features/module-manager/generated/archivedModules.documents";
import { createModule, createWorkItem, getWorkspace, getWorkflowCatalog, selectModuleForProfile, graphql, getModules } from "./support";

export async function managerFixture(request: APIRequestContext, label: string) {
  const project = await getWorkspace(request);
  const catalog = await getWorkflowCatalog(request, project.id);
  const moduleType = catalog.issue_types.nodes.find((type) => type.level === "module")!;
  const storyType = catalog.issue_types.nodes.find((type) => type.name === "Story")!;
  const folder = await mkdtemp(join(tmpdir(), "ticketry-manager-"));
  const prefix = `Manager ${label} ${crypto.randomUUID().slice(0, 8)}`;
  const first = await createModule(request, project.id, { name: `${prefix} Alpha`, issue_type_id: moduleType.id });
  const second = await createModule(request, project.id, { name: `${prefix} Beta`, issue_type_id: moduleType.id });
  await selectModuleForProfile(request, project.id, first.id, folder);
  await selectModuleForProfile(request, project.id, second.id, folder);
  const story = await createWorkItem(request, project.id, {
    name: `${prefix} Story`, issue_type_id: storyType.id, parent_id: first.id,
  });
  return { project, first, second, story, folder, prefix, cleanup: () => rm(folder, { recursive: true, force: true }) };
}

export async function visitManager(page: Page, selectedName: string) {
  await page.goto("/");
  const tab = page.getByRole("tab", { name: selectedName, exact: true });
  await tab.click();
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await page.getByRole("button", { name: "Open Module Manager", exact: true }).click();
  const manager = page.getByRole("region", { name: "Module Manager", exact: true });
  await expect(manager.getByRole("searchbox", { name: "Search modules" })).toBeFocused();
  return manager;
}

/** Refuse one public network operation, then let every subsequent request reach the real adapter. */
export async function refuseNext(page: Page, operation: string, persistent = false) {
  let remaining = persistent ? Infinity : 1;
  const handler = async (route: Route) => {
    if (route.request().postDataJSON()?.operationName === operation && remaining > 0) {
      remaining--;
      await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ errors: [{ message: `Injected ${operation} refusal` }] }) });
    } else await route.fallback();
  };
  await page.route("**/graphql", handler);
  return () => page.unroute("**/graphql", handler);
}

export async function readManagerModule(request: APIRequestContext, projectId: string, id: string) {
  const active = (await getModules(request, projectId)).find((row) => row.id === id);
  if (active) return active;
  const data = await graphql(request, ModuleManagerArchivedModulesDocument, { projectId, offset: 0, limit: 1000 });
  const archived = data.modules.nodes.find((row) => row.id === id);
  expect(archived).toBeTruthy();
  return archived!;
}

/** Serve one authoritative status snapshot holding `count` live agents on the module. */
export async function streamLiveAgents(page: Page, moduleId: string, taskId: string, count: number) {
  const names = Array.from({ length: count }, (_, index) => `Overflow agent ${index + 1}`);
  await page.route("**/graphql/subscribe", async (route) => {
    const request = JSON.parse(route.request().postDataJSON()?.request ?? "{}");
    if (request.operationName !== "RunStatusStream") return route.fallback();
    const projectId: string = request.variables.projectId;
    const now = new Date().toISOString();
    const runs = names.map((agent) => ({
      agent_run_id: crypto.randomUUID(), project_id: projectId, task_id: taskId, module_id: moduleId, agent, scope: "task",
      launch_state: null, launch_model: null, stage_skill_availability: null, started_at: now, state: "working",
      effective_state: "working", attention_reason: null, updated_at: now, provider_session_id: null, output_sequence: 0, last_output_at: null,
    }));
    const frames = [
      { __typename: "RunStatusSnapshot", project_id: projectId, cursor: 0, at: now, runs, automation_attempts: [] },
      { __typename: "RunStatusCaughtUp", project_id: projectId, cursor: 0 },
    ].map((frame) => `data: ${JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } })}\n\n`);
    await route.fulfill({ status: 200, contentType: "text/event-stream", body: frames.join("") });
  });
  return names;
}
