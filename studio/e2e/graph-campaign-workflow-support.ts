import type { APIRequestContext } from "@playwright/test";
import {
  CreateWorkTrackerIssueTypeDocument,
  CreateWorkTrackerStateDocument,
  CreateWorkTrackerTransitionDocument,
  SetWorkTrackerStartStateDocument,
  UpsertWorkTrackerLaunchBindingDocument,
} from "../src/features/workflows/generated/workflows.documents";
import { getWorkflowCatalog, graphql } from "./support";

/** Core starts without Story workflows. Author the disposable campaign fixture
 * through the same generated operations as Settings, preserving seeded types. */
export async function ensureCampaignWorkflow(request: APIRequestContext, projectId: string) {
  let catalog = await getWorkflowCatalog(request, projectId);
  if (catalog.issue_types.nodes.some(type => type.name === "Story") &&
      catalog.issue_types.nodes.some(type => type.name === "Implementation")) return;
  for (const [name, group] of [["Implement", "started"], ["Review", "started"], ["Done", "completed"]]) {
    if (!catalog.states.nodes.some(state => state.name === name)) {
      await graphql(request, CreateWorkTrackerStateDocument, { projectId, name: name!, group: group!, color: "#64748b" });
      catalog = await getWorkflowCatalog(request, projectId);
    }
  }
  for (const name of ["Story", "Implementation"]) {
    if (!catalog.issue_types.nodes.some(type => type.name === name)) {
      await graphql(request, CreateWorkTrackerIssueTypeDocument, { projectId, name, level: "task", color: "#64748b" });
      catalog = await getWorkflowCatalog(request, projectId);
    }
    let type = catalog.issue_types.nodes.find(type => type.name === name)!;
    const implement = catalog.states.nodes.find(state => state.name === "Implement")!;
    if (type.start_state !== implement.id) {
      await graphql(request, SetWorkTrackerStartStateDocument, { id: type.id, startStateId: implement.id, workflowRevision: type.workflow_revision });
      catalog = await getWorkflowCatalog(request, projectId);
    }
    for (const [fromName, toName] of [["Implement", "Review"], ["Implement", "Done"], ["Review", "Done"]]) {
      type = catalog.issue_types.nodes.find(type => type.name === name)!;
      const from = catalog.states.nodes.find(state => state.name === fromName)!;
      const to = catalog.states.nodes.find(state => state.name === toName)!;
      if (!type.transitions.nodes.some(edge => edge.from_state === from.id && edge.to_state === to.id)) {
        await graphql(request, CreateWorkTrackerTransitionDocument, { issueTypeId: type.id, fromStateId: from.id, toStateId: to.id, agentAllowed: true, handoff: false, workflowRevision: type.workflow_revision });
        catalog = await getWorkflowCatalog(request, projectId);
      }
    }
    type = catalog.issue_types.nodes.find(type => type.name === name)!;
    await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
      issueTypeId: type.id, stateId: implement.id, workflowRevision: type.workflow_revision,
      prompt: "Run the disposable campaign fixture.", requiredSkills: [], stageSkills: [],
      autoStart: false, subtreeRunEnabled: false,
    });
    catalog = await getWorkflowCatalog(request, projectId);
  }
}
