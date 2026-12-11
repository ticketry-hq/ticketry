import { expect, test } from "@playwright/test";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { featureSuite } from "./featureSuite";
import { configureCodexDefault, createWorkItem, getWorkflowCatalog, graphql, openWorkItem } from "../support";
import { cleanupWorkItemsFixture, fixture, names, openFeatureModule, seedProject } from "../work-items-migration-support";
import { closeStatePolicy, openStatePolicy, seededState } from "../workflow-policy-support";
import { compactWorktrackerId } from "../../src/shared/api/generatedWorktracker";
import { emitMergeChanged, installMergeStatusFeed, mockModuleMergeQueue } from "../merge-status-support";
import { ExecutionModuleMergeQueueRunsDocument } from "../../src/features/execution/generated/moduleMergeQueue.documents";
import { UpdateWorkTrackerTransitionDocument, UpsertWorkTrackerLaunchBindingDocument } from "../../src/features/workflows/generated/workflows.documents";
import { completeFixture } from "../agent-launch-support";

featureSuite("stage-pipelines", { profile: "first-run", isolation: "case" }, () => {
  test.beforeAll(async ({ request }) => {
    await configureCodexDefault(request);
    await seedProject(request);
  });
  test.afterAll(async () => { await cleanupWorkItemsFixture(); });
  test("Run item adds a separate run while the pipeline holds its final move", { tag: ["@case-pipeline-held-run-item", "@edition-core"] }, async ({ request }) => {
    const ideas = seededState("Ideas");
    const grill = seededState("Grill");
    const issueTypeId = fixture.storyType.id;
    const revision = async () => (await getWorkflowCatalog(request, fixture.project.id)).issue_types.nodes
      .find(type => type.id === issueTypeId)!.workflow_revision;
    await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
      issueTypeId, stateId: ideas.id, workflowRevision: await revision(),
      prompt: "Prepare the fixture ticket.", requiredSkills: [], stageSkills: [],
      profile: null, modelId: null, reasoningId: null, autoStart: false, subtreeRunEnabled: false,
      pipeline: {
        version: 1, success_state_id: grill.id,
        steps: [{ kind: "agent", name: "Prepare this ticket", prompt: "Prepare the fixture ticket." }],
      },
    });
    const item = await createWorkItem(request, fixture.project.id, {
      name: "Run beside held pipeline", parent_id: fixture.module.id, issue_type_id: issueTypeId,
    });
    const runs = async () => (await graphql(request, ExecutionModuleMergeQueueRunsDocument, {
      issueIds: [compactWorktrackerId(item.id)],
    })).runs.nodes;
    const providerDirectory = process.env.TICKETRY_E2E_PROVIDER_DIR!;
    await writeFile(join(providerDirectory, "agent-control.json"), JSON.stringify({
      mode: "success",
      signalCalls: [{ signal: "finish-stage", calls: [{ name: "complete_pipeline_step", arguments: { success: true } }] }],
    }));
    const start = async () => {
      const response = await request.post("/run-item", { data: { issueId: item.id, host: "terminal" } });
      const body = await response.json();
      expect(response.ok(), JSON.stringify(body)).toBe(true);
      expect(body.agent_run_id).toBeTruthy();
      return body.agent_run_id as string;
    };

    const kickoff = await start();
    try {
      expect(await runs()).toMatchObject([{ status: "running", currentStepIndex: 0 }]);
      await graphql(request, UpdateWorkTrackerTransitionDocument, {
        issueTypeId, fromStateId: ideas.id, toStateId: grill.id, agentAllowed: false, handoff: false,
        workflowRevision: await revision(),
      });
      await writeFile(join(providerDirectory, `${kickoff}.finish-stage`), "");
      await expect.poll(runs, { timeout: 15_000 }).toMatchObject([{ status: "held", currentStepIndex: 1 }]);
    } finally {
      await completeFixture(kickoff);
    }
    const held = await runs();
    const added = await start();
    try {
      expect(added).not.toBe(kickoff);
      expect(await runs()).toEqual(held);
    } finally {
      await completeFixture(added);
    }
  });
  test("shows a child's Merge turn, failure output and integrated range", { tag: ["@case-pipeline-merge-progress", "@edition-core"] }, async ({ page }) => {
    await installMergeStatusFeed(page);
    const controlled = await mockModuleMergeQueue(page, [fixture.blocker.id, fixture.hierarchyChild.id].map(compactWorktrackerId));
    await openFeatureModule(page, names.module);
    await openWorkItem(page, names.hierarchyParent);
    await page.getByTestId("child-issues").getByRole("button", { name: new RegExp(names.hierarchyChild) }).click();
    await expect(page.getByTestId("issue-name")).toContainText(names.hierarchyChild);
    const merge = page.getByRole("region", { name: "Pipeline progress" }).getByTestId("pipeline-merge-step");
    await expect(merge).toContainText("#1 in merge queue · MERGE-700 merging");
    controlled.setPhase(1, "failed", { status: "failed", attemptNumber: 2, output: "merge check failed: browser fixture", failureReason: "Check failed" });
    await emitMergeChanged(page, fixture.hierarchyChild.id);
    await expect(merge).toContainText("failed attempt 2 of 3");
    await merge.getByText("Last failure output", { exact: true }).click();
    await expect(merge.getByText("merge check failed: browser fixture", { exact: true })).toBeVisible();
    controlled.setPhase(1, "integrated", { status: "succeeded", integratedRange: "abc123..def456" });
    await emitMergeChanged(page, fixture.hierarchyChild.id);
    await expect(merge).toContainText("abc123..def456");
    await page.reload();
    await expect(page.getByTestId("issue-name")).toContainText(names.hierarchyChild);
    await expect(merge).toContainText("abc123..def456");
  });
  test("state configuration explains the system-owned Merge step", { tag: ["@case-pipeline-merge-note", "@edition-core"] }, async ({ page }) => {
    const state = seededState("Implement");
    await openFeatureModule(page, names.module);
    const panel = await openStatePolicy(page, state.name);
    await expect(panel.getByTestId("parallel-subtree-merge-note")).toHaveText("Parallel subtree runs append a Merge step.");
    await expect(panel.getByRole("button", { name: /^Merge$/ })).toHaveCount(0);
    await closeStatePolicy(page, state.name);
    await openStatePolicy(page, state.name);
    await expect(page.getByTestId("parallel-subtree-merge-note")).toBeVisible();
  });
});
