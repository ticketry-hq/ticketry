import { expect, test } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { configureCodexDefault } from "../support";
import { cleanupWorkItemsFixture, fixture, names, openFeatureModule, seedProject } from "../work-items-migration-support";
import { closeStatePolicy, openStatePolicy, seededState } from "../workflow-policy-support";
import { openWorkItem } from "../support";
import { compactWorktrackerId } from "../../src/shared/api/generatedWorktracker";
import { emitMergeChanged, installMergeStatusFeed, mockModuleMergeQueue } from "../merge-status-support";

featureSuite("stage-pipelines", { profile: "first-run", isolation: "case" }, () => {
  test.beforeAll(async ({ request }) => {
    await configureCodexDefault(request);
    await seedProject(request);
  });
  test.afterAll(async () => { await cleanupWorkItemsFixture(); });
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
