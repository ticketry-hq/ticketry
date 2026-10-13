import { readFile } from "node:fs/promises";
import type { APIRequestContext } from "@playwright/test";
import { resolveEdition } from "../scripts/edition-build-policy.mjs";
import {
  CreateWorkTrackerIssueTypeDocument, CreateWorkTrackerStateDocument,
  CreateWorkTrackerTransitionDocument, SetWorkTrackerStartStateDocument,
  UpsertWorkTrackerLaunchBindingDocument,
} from "../src/features/workflows/generated/workflows.documents";
import { configureCodexDefault, getWorkflowCatalog, graphql } from "./support";

// Core deliberately starts with an empty workflow. Cases exercising authored
// workflows create their own disposable catalog through the public contracts;
// onboarding and empty-slate cases never call this helper.
export async function ensureAuthoredCoreWorkflow(request: APIRequestContext, projectId: string) {
  if (resolveEdition().edition !== "core") return;
  let catalog = await getWorkflowCatalog(request, projectId);
  if (catalog.issue_types.nodes.some((row) => row.name === "Story")) return;
  await configureCodexDefault(request);
  const defaults = JSON.parse(await readFile(new URL("../src-tauri/resources/work-management/reviewed_defaults.json", import.meta.url), "utf8")) as {
    states: { name: string; group: string; color: string; autoStart: boolean }[];
    issueTypes: string[];
    requiredSkills: Record<string, string[]>;
    prompts: Record<string, Record<string, string>>;
    workflows: Record<string, { start: string; states: string[]; transitions: [string, string, { agentAllowed: boolean }][] }>;
  };
  const states = new Map(catalog.states.nodes.map((row) => [row.name, row.id]));
  for (const state of defaults.states) {
    if (!states.has(state.name)) {
      const created = await graphql(request, CreateWorkTrackerStateDocument, { projectId, name: state.name, group: state.group, color: state.color });
      states.set(state.name, created.create_state.id);
    }
  }
  for (const name of defaults.issueTypes) {
    const created = await graphql(request, CreateWorkTrackerIssueTypeDocument, { projectId, name, level: "task", color: "#0EA5E9" });
    const id = created.create_issue_type.id;
    const revision = async () => {
      catalog = await getWorkflowCatalog(request, projectId);
      return catalog.issue_types.nodes.find((row) => row.id === id)!.workflow_revision;
    };
    const workflow = defaults.workflows[name];
    await graphql(request, SetWorkTrackerStartStateDocument, { id, startStateId: states.get(workflow.start)!, workflowRevision: await revision() });
    for (const [from, to, edge] of workflow.transitions) {
      await graphql(request, CreateWorkTrackerTransitionDocument, {
        issueTypeId: id, fromStateId: states.get(from)!, toStateId: states.get(to)!,
        agentAllowed: edge.agentAllowed, handoff: false, workflowRevision: await revision(),
      });
    }
    for (const state of defaults.states.filter((row) => workflow.states.includes(row.name))) {
      await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
        issueTypeId: id, stateId: states.get(state.name)!, workflowRevision: await revision(),
        prompt: defaults.prompts[name][state.name], requiredSkills: defaults.requiredSkills[state.name],
        stageSkills: [], autoStart: state.autoStart, subtreeRunEnabled: name === "Story" && state.name !== "Ideas",
      });
    }
  }
}
