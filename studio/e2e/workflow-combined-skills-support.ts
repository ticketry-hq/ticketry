import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { expect, type APIRequestContext, type Locator, type Page } from "@playwright/test";
import { UpsertWorkTrackerLaunchBindingDocument } from "../src/features/workflows/generated/workflows.documents";
import { graphql, openWorkItem } from "./support";
import {
  installSkill,
  issueTypeNode,
  launchBinding,
  openStatePolicy,
  seededState,
  workflowWrite,
} from "./workflow-policy-support";
import { fixture, names, openFeatureModule } from "./work-items-migration-support";

const PINNED_REQUIRED_SKILLS: string[] = JSON.parse(readFileSync(
  new URL("../src-tauri/resources/launch/skills.lock.json", import.meta.url),
  "utf8",
)).selected_packages;

/**
 * A pinned Required skill that Codex's user roots do not hold, so the case can
 * prove a deterministic "missing but saveable" chip on any machine. The
 * disposable module roots start empty for every case.
 */
function pinnedSkillMissingForCodex(exclude: string[]): string {
  const userRoot = join(process.env.CODEX_HOME ?? join(homedir(), ".codex"), "skills");
  const name = PINNED_REQUIRED_SKILLS.find((candidate) => !exclude.includes(candidate)
    && !existsSync(join(userRoot, candidate))
    && !existsSync(join(userRoot, ".system", candidate)));
  expect(name, `a pinned Required skill absent from ${userRoot}`).toBeTruthy();
  return name!;
}

/** Count browser launch-binding writes until the returned stop is called. */
function countBindingWrites(page: Page): () => number {
  let writes = 0;
  const listener = (sent: { url(): string; postDataJSON(): { operationName?: string } | null }) => {
    if (sent.url().endsWith("/graphql")
      && sent.postDataJSON()?.operationName === "UpsertWorkTrackerLaunchBinding") writes += 1;
  };
  page.on("request", listener);
  return () => {
    page.off("request", listener);
    return writes;
  };
}

async function commitTag(page: Page, input: Locator, name: string): Promise<void> {
  const saved = workflowWrite(page, "UpsertWorkTrackerLaunchBinding");
  await input.fill(name);
  await input.press("Enter");
  await saved;
}

/**
 * Configure Stage and Required skills together on one stage through the
 * production state editor: existing and new chips in both fields, provider
 * change and both Rechecks against real disposable skill directories,
 * cross-field preservation, missing-skill saves, the pinned-catalog refusal
 * and reload persistence, all read back through public GraphQL.
 */
export async function proveCombinedSkillConfiguration({ page, request }: {
  page: Page;
  request: APIRequestContext;
}) {
  const grill = seededState("Grill");
  const codexRoot = `${fixture.folder}/.agents/skills`;
  const claudeRoot = `${fixture.folder}/.claude/skills`;
  const stageInstalled = "e2e-combined-stage";
  const stageEntered = "E2E-Combined-Stage";
  const stageAbsent = "e2e-combined-absent";
  const stageAdded = "e2e-combined-added";
  const requiredVisible = "to-spec";
  const requiredMissing = pinnedSkillMissingForCodex([requiredVisible]);
  const requiredAdded = PINNED_REQUIRED_SKILLS
    .find((name) => name !== requiredVisible && name !== requiredMissing)!;
  const unlisted = "e2e-combined-unlisted";
  // A case-only directory: Required skills keep the pinned spelling anyway.
  await installSkill(codexRoot, "To-Spec");
  await installSkill(codexRoot, stageInstalled);
  await installSkill(codexRoot, unlisted);
  await installSkill(claudeRoot, requiredVisible);

  const binding = async () => (await launchBinding(request, fixture.storyType.id, grill.id))!;
  const original = await binding();
  expect(original, "the seeded Grill launch binding").toBeTruthy();
  await graphql(request, UpsertWorkTrackerLaunchBindingDocument, {
    issueTypeId: fixture.storyType.id,
    stateId: grill.id,
    workflowRevision: (await issueTypeNode(request, fixture.storyType.id)).workflow_revision,
    // The operation forwards every variable, so keep the rest of the binding.
    prompt: original.prompt,
    modelId: original.model,
    reasoningId: original.reasoning,
    profile: original.profile,
    autoStart: original.auto_start,
    subtreeRunEnabled: original.subtree_run_enabled,
    stageSkills: [stageEntered, stageAbsent],
    requiredSkills: [requiredVisible, requiredMissing],
  });
  const lists = async () => {
    const row = await binding();
    return { stage: row.stage_skills, required: row.required_skills, prompt: row.prompt };
  };

  await openFeatureModule(page, names.module);
  await openWorkItem(page, names.parent);
  let panel = await openStatePolicy(page, grill.name);
  const provider = panel.getByRole("combobox", { name: "Agent/provider" });
  if (await provider.inputValue() !== "codex") {
    const saved = workflowWrite(page, "UpsertWorkTrackerLaunchBinding");
    await provider.selectOption("codex");
    await saved;
  }
  const expectStage = (name: string) => panel.getByRole("listitem", { name: `Skill ${name}`, exact: true });
  const expectRequired = (name: string) =>
    panel.getByRole("listitem", { name: `Required skill ${name}`, exact: true });
  const stageInput = () => panel.getByRole("textbox", { name: "Skills", exact: true });
  const requiredInput = () => panel.getByRole("textbox", { name: "Required skills", exact: true });
  const stageStatus = () => panel.getByRole("status", { name: "Skill availability", exact: true });
  const requiredStatus = () => panel.getByRole("status", { name: "Required skill availability", exact: true });

  // Opening checks both existing lists for the stage provider without writing.
  await page.reload();
  let stopCounting = countBindingWrites(page);
  panel = await openStatePolicy(page, grill.name);
  await expect(expectStage(stageEntered)).toContainText("Available to codex");
  await expect(expectStage(stageAbsent)).toContainText("Missing for codex");
  await expect(stageStatus()).toContainText(`codex cannot see ${stageAbsent}.`);
  await expect(stageStatus()).toContainText(codexRoot);
  await expect(stageStatus()).toContainText("Saving is still allowed");
  await expect(expectRequired(requiredVisible)).toContainText("Available to codex");
  await expect(expectRequired(requiredMissing)).toContainText("Missing for codex");
  await expect(requiredStatus()).toContainText(`codex cannot see ${requiredMissing}.`);
  await expect(requiredStatus())
    .toContainText("Saving still requires a name in the pinned required-skill allow-list");
  expect(stopCounting()).toBe(0);
  expect(await lists()).toEqual({
    stage: [stageEntered, stageAbsent],
    required: [requiredVisible, requiredMissing],
    prompt: original.prompt,
  });

  // A Stage edit saves installed spelling and keeps a missing name, while the
  // Required list keeps its configured spelling and the prompt is untouched.
  await commitTag(page, stageInput(), stageAdded);
  await expect.poll(lists).toEqual({
    stage: [stageInstalled, stageAbsent, stageAdded],
    required: [requiredVisible, requiredMissing],
    prompt: original.prompt,
  });
  await expect(expectStage(stageAdded)).toContainText("Missing for codex");

  // A new allowed Required name saves whether or not the provider sees it.
  await commitTag(page, requiredInput(), requiredAdded);
  await expect.poll(lists).toEqual({
    stage: [stageInstalled, stageAbsent, stageAdded],
    required: [requiredVisible, requiredMissing, requiredAdded],
    prompt: original.prompt,
  });
  await expect(expectRequired(requiredAdded)).toContainText(/Available to codex|Missing for codex/);

  // Installing by hand and Recheck refresh each field without a write.
  await installSkill(codexRoot, requiredMissing);
  await installSkill(codexRoot, stageAbsent);
  stopCounting = countBindingWrites(page);
  await panel.getByRole("button", { name: "Recheck required skills" }).click();
  await expect(expectRequired(requiredMissing)).toContainText("Available to codex");
  await panel.getByRole("button", { name: "Recheck skills" }).click();
  await expect(expectStage(stageAbsent)).toContainText("Available to codex");
  await expect(expectStage(stageAdded)).toContainText("Missing for codex");
  expect(stopCounting()).toBe(0);

  // A disk-visible Required name outside the pinned catalog is refused and
  // neither list changes.
  await commitTag(page, requiredInput(), unlisted);
  await expect(panel).toContainText(`Required skill '${unlisted}' is not in the pinned upstream snapshot.`);
  await expect(expectRequired(unlisted)).toContainText("Available to codex");
  expect(await lists()).toEqual({
    stage: [stageInstalled, stageAbsent, stageAdded],
    required: [requiredVisible, requiredMissing, requiredAdded],
    prompt: original.prompt,
  });

  // After reload the refused name is gone; a provider change re-checks both
  // fields against the new provider's roots and preserves both lists.
  await page.reload();
  panel = await openStatePolicy(page, grill.name);
  await expect(panel.getByRole("list", { name: "Selected required skills" }).getByRole("listitem"))
    .toHaveText([new RegExp(`^${requiredVisible}`), new RegExp(`^${requiredMissing}`), new RegExp(`^${requiredAdded}`)]);
  const saved = workflowWrite(page, "UpsertWorkTrackerLaunchBinding");
  await panel.getByRole("combobox", { name: "Agent/provider" }).selectOption("claude");
  await saved;
  await expect(expectStage(stageInstalled)).toContainText("Missing for claude");
  await expect(expectRequired(requiredVisible)).toContainText("Available to claude");
  await expect(stageStatus()).toContainText(`claude cannot see ${stageInstalled}`);
  await expect(stageStatus()).toContainText(claudeRoot);
  await expect.poll(lists).toEqual({
    stage: [stageInstalled, stageAbsent, stageAdded],
    required: [requiredVisible, requiredMissing, requiredAdded],
    prompt: original.prompt,
  });

  await page.reload();
  panel = await openStatePolicy(page, grill.name);
  await expect(panel.getByRole("combobox", { name: "Agent/provider" })).toHaveValue("claude");
  await expect(panel.getByRole("list", { name: "Selected skills" }).getByRole("listitem"))
    .toHaveText([new RegExp(`^${stageInstalled}`), new RegExp(`^${stageAbsent}`), new RegExp(`^${stageAdded}`)]);
  await expect(expectStage(stageAbsent)).toContainText("Missing for claude");
  await expect(expectRequired(requiredVisible)).toContainText("Available to claude");
}
