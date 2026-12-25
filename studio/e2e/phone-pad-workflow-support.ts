import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { UpsertWorkTrackerLaunchBindingDocument } from "../src/features/workflows/generated/workflows.documents";
import { padTab, type PadBoardContext } from "./phone-pad-shell-support";
import { getWorkflowCatalog, graphql } from "./support";

/** The Story's rules in Ideas, as the Mac has them. */
async function rulesOnTheMac(request: APIRequestContext, { projectId, storyTypeId }: PadBoardContext) {
  const catalog = await getWorkflowCatalog(request, projectId);
  const state = (name: string) => catalog.states.nodes.find((one) => one.name === name)!.id;
  const type = catalog.issue_types.nodes.find(({ id }) => id === storyTypeId)!;
  const ideas = state("Ideas");
  return {
    ideas,
    revision: type.workflow_revision,
    binding: type.launch_bindings.nodes.find((one) => one.state === ideas),
    to: (name: string) => type.transitions.nodes.find((one) => one.from_state === ideas && one.to_state === state(name)),
  };
}

/** Changed and saved on an iPad, then changed on the Mac while the iPad still edits. */
export async function padStateRules(
  page: Page,
  pad: PadBoardContext & { pair: (page: Page) => Promise<void> },
  request: APIRequestContext,
): Promise<void> {
  await page.setViewportSize({ width: 1194, height: 834 });
  await pad.pair(page);
  await padTab(page, pad.module.name).click();
  const gear = page.getByRole("button", { name: "Rules for Ideas" });
  const sheet = page.getByRole("dialog", { name: "Rules for Ideas" });
  const save = sheet.getByRole("button", { name: "Save rules" });
  const prompt = sheet.getByRole("textbox", { name: "Prompt" });
  const skills = sheet.getByRole("textbox", { name: /^Skills/ });
  const review = sheet.getByRole("combobox", { name: "Review" });
  await gear.click();
  await expect(sheet).toContainText("This counts for every Story in Ideas, in all modules, not for one ticket.");
  await expect(save).toBeDisabled();
  await expect(review).toHaveValue("nobody");

  // Closed and opened again, the unsaved change is still there; undone, nothing is.
  await prompt.fill("Never saved.");
  await page.keyboard.press("Escape");
  await expect(gear).toBeFocused();
  await gear.click();
  await expect(prompt).toHaveValue("Never saved.");
  await sheet.getByRole("button", { name: "Undo changes" }).click();
  await expect(prompt).not.toHaveValue("Never saved.");

  const before = await rulesOnTheMac(request, pad);
  await prompt.fill("Pad says what to do.");
  await skills.fill("pad-skill\nother-pad-skill");
  await review.selectOption("Only a person");
  await sheet.getByRole("combobox", { name: "Grill" }).selectOption("Only a person");
  await save.click();
  await expect(sheet).toHaveCount(0);
  await expect(page.getByText("Rules saved for every Story in Ideas")).toBeVisible();
  const saved = await rulesOnTheMac(request, pad);
  expect(saved.revision).toBeGreaterThan(before.revision);
  expect(saved.binding).toMatchObject({
    prompt: "Pad says what to do.", stage_skills: ["pad-skill", "other-pad-skill"],
    auto_start: before.binding?.auto_start ?? false,
  });
  expect(saved.to("Review")?.agent_allowed).toBe(false);
  expect(saved.to("Grill")?.agent_allowed).toBe(false);
  expect(saved.to("Spec")?.agent_allowed).toBe(true);

  await gear.click();
  await prompt.fill("Pad's second thought.");
  const { auto_start: autoStart, subtree_run_enabled: subtreeRunEnabled } = saved.binding!;
  await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
    issueTypeId: pad.storyTypeId, stateId: saved.ideas, workflowRevision: saved.revision,
    prompt: "The Mac was first.", requiredSkills: [], stageSkills: ["mac-skill"],
    profile: null, modelId: null, reasoningId: null, autoStart, subtreeRunEnabled,
  });
  await save.click();
  await expect(sheet.getByRole("alert")).toContainText("These rules were changed meanwhile.");
  await expect(prompt).toHaveValue("Pad's second thought.");
  await expect(skills).toHaveValue("mac-skill");
  expect((await rulesOnTheMac(request, pad)).binding?.prompt).toBe("The Mac was first.");
  await save.click();
  await expect(sheet).toHaveCount(0);
  expect((await rulesOnTheMac(request, pad)).binding).toMatchObject({
    prompt: "Pad's second thought.", stage_skills: ["mac-skill"],
  });
}
