import type { APIRequestContext } from "@playwright/test";
import reviewedDefaults from "../src-tauri/resources/work-management/reviewed_defaults.json" with { type: "json" };
import {
  CreateWorkTrackerIssueTypeDocument,
  CreateWorkTrackerStateDocument,
  CreateWorkTrackerTransitionDocument,
  SetWorkTrackerStartStateDocument,
  UpsertWorkTrackerLaunchBindingDocument,
} from "../src/features/workflows/generated/workflows.documents";
import { getWorkflowCatalog, graphql } from "./support";

const taskTypes = ["Story", "Implementation"] as const;
const stageSkills: Record<string, string[]> = {
  Grill: ["grill-with-docs"], Spec: ["to-spec"], Tickets: ["to-tickets"],
};
const requiredSkills: Record<string, string[]> = reviewedDefaults.requiredSkills;

/**
 * Opt-in task catalogue for browser journeys, written through public workflow
 * operations. Core's structural Module and product defaults stay untouched.
 * Existing task types retain their workflows, including case-specific graph
 * campaign policy; only newly created types receive the reviewed workflow.
 * Publicly created fixture states are intentionally unprotected.
 */
export async function ensureWorkflowFixture(request: APIRequestContext, projectId: string) {
  const read = () => getWorkflowCatalog(request, projectId);
  const catalog = await read();
  for (const seed of reviewedDefaults.states) {
    if (!catalog.states.nodes.some(state => state.name === seed.name)) {
      await graphql(request, CreateWorkTrackerStateDocument, {
        projectId, name: seed.name, group: seed.group, color: seed.color,
      });
    }
  }
  const states = (await read()).states.nodes;
  const stateId = (name: string) => {
    const state = states.find(row => row.name === name);
    if (!state) throw new Error(`Missing browser fixture state ${name}`);
    return state.id;
  };
  for (const name of taskTypes) {
    if ((await read()).issue_types.nodes.some(type => type.name === name)) continue;
    const created = await graphql(request, CreateWorkTrackerIssueTypeDocument, {
      projectId, name, level: "task", color: "",
    });
    const id = created.create_issue_type.id;
    const revision = async () => {
      const type = (await read()).issue_types.nodes.find(row => row.id === id);
      if (!type) throw new Error(`Missing browser fixture issue type ${name}`);
      return type.workflow_revision;
    };
    const workflow = reviewedDefaults.workflows[name];
    await graphql(request, SetWorkTrackerStartStateDocument, {
      id, startStateId: stateId(workflow.start), workflowRevision: await revision(),
    });
    // Each guarded write advances the type's revision; never reuse a snapshot.
    for (const edge of workflow.transitions) {
      const [from, to, metadata] = edge as [string, string, { agentAllowed: boolean }];
      await graphql(request, CreateWorkTrackerTransitionDocument, {
        issueTypeId: id, fromStateId: stateId(from), toStateId: stateId(to),
        agentAllowed: metadata.agentAllowed, handoff: false,
        workflowRevision: await revision(),
      });
    }
    const prompts: Record<string, string> = reviewedDefaults.prompts[name];
    for (const stateName of workflow.states) {
      const state = reviewedDefaults.states.find(row => row.name === stateName)!;
      await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
        issueTypeId: id, stateId: stateId(stateName), workflowRevision: await revision(),
        prompt: prompts[stateName] ?? "", requiredSkills: requiredSkills[stateName] ?? [],
        stageSkills: stageSkills[stateName] ?? [], profile: null, modelId: null,
        reasoningId: null, autoStart: state.autoStart,
        subtreeRunEnabled: name === "Story" && stateName !== "Ideas",
      });
    }
  }
  return read();
}
