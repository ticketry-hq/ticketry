import { expect, type APIRequestContext } from "@playwright/test";
import {
  CreateWorkTrackerIssueTypeDocument,
  CreateWorkTrackerStateDocument,
  CreateWorkTrackerTransitionDocument,
  SetWorkTrackerStartStateDocument,
  UpsertWorkTrackerLaunchBindingDocument,
} from "../src/features/workflows/generated/workflows.documents";
import { createProject, getProjects, getWorkflowCatalog, graphql } from "./support";

/**
 * Core starts with only Module. Provision this feature's small workflow through
 * public operations before its shared work-item fixture needs task types.
 * Story execution stays disabled until the case explicitly enables it.
 */
export async function prepareGraphCampaignWorkflow(request: APIRequestContext) {
  const project = (await getProjects(request)).find(row => row.slug === "CDN")
    ?? await createProject(request, { name: "Coding", slug: "CDN", description: "" });
  const read = () => getWorkflowCatalog(request, project.id);
  const states = [
    { name: "Implement", group: "started", color: "#F59E0B" },
    { name: "Review", group: "started", color: "#08BDBA" },
    { name: "Done", group: "completed", color: "#46A758" },
  ];
  for (const state of states) {
    const existing = (await read()).states.nodes.find(row => row.name === state.name);
    if (existing) expect(existing.group, `${state.name} state group`).toBe(state.group);
    else await graphql(request, CreateWorkTrackerStateDocument, { projectId: project.id, ...state });
  }
  const catalog = await read();
  const stateId = (name: string) => catalog.states.nodes.find(row => row.name === name)!.id;
  for (const name of ["Implementation", "Story"]) {
    let type = (await read()).issue_types.nodes.find(row => row.name === name);
    if (!type) {
      const created = await graphql(request, CreateWorkTrackerIssueTypeDocument, {
        projectId: project.id, name, level: "task", color: "#33B1FF",
      });
      type = (await read()).issue_types.nodes.find(row => row.id === created.create_issue_type.id)!;
    }
    expect(type.level, `${name} issue type level`).toBe("task");
    const typeId = type.id;
    const readType = async () => (await read()).issue_types.nodes.find(row => row.id === typeId)!;
    if (type.start_state == null) {
      await graphql(request, SetWorkTrackerStartStateDocument, {
        id: typeId, startStateId: stateId("Implement"), workflowRevision: type.workflow_revision,
      });
    } else expect(type.start_state, `${name} initial state`).toBe(stateId("Implement"));
    if (name === "Implementation") {
      for (const [from, to] of [["Implement", "Review"], ["Review", "Done"]]) {
        const current = await readType();
        const fromStateId = stateId(from!);
        const toStateId = stateId(to!);
        const existing = current.transitions.nodes.find(edge => edge.from_state === fromStateId && edge.to_state === toStateId);
        if (!existing) await graphql(request, CreateWorkTrackerTransitionDocument, {
          issueTypeId: typeId, fromStateId, toStateId, agentAllowed: true, handoff: false,
          workflowRevision: current.workflow_revision,
        });
      }
    }
    const current = await readType();
    await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
      issueTypeId: typeId, stateId: stateId("Implement"), workflowRevision: current.workflow_revision,
      prompt: "Complete this work item's current stage, then move it to its next workflow state.",
      requiredSkills: [], stageSkills: [], profile: null, modelId: null, reasoningId: null,
      autoStart: false, subtreeRunEnabled: false,
    });
  }
}
