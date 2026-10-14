import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { clearModuleLinkEventually, completeFixture, observeLaunch } from "./agent-launch-support";
import { fixture, names, openFeatureModule as openModule } from "./work-items-migration-support";
import { configureCodexDefault, getProviderCatalog, graphql, openWorkItem, selectModuleForProfile } from "./support";
import { LoadModuleLinksDocument } from "../src/features/module-links/generated/moduleLinks.documents";
import { UpdateProviderCatalogDocument } from "../src/features/settings/generated/providerCatalog.documents";
import { ScratchTerminalSessionsDocument } from "../src/features/agents/terminal/generated/terminalSessions.documents";

type PlanningContext = { page: Page; request: APIRequestContext };

async function pressPlanningShortcut(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Open Settings" }).focus();
  await page.keyboard.press("n");
}

async function scratchRunIds(request: APIRequestContext): Promise<string[]> {
  return (await graphql(request, ScratchTerminalSessionsDocument, {
    projectId: fixture.project.id, moduleId: fixture.module.id, limit: 25,
  })).terminal_sessions.sessions.map(row => row.agent_run_id);
}

/** An unlinked module is gated before selection, so N cannot bypass folder setup. */
export async function planningFolderGateAndCancel({ page, request }: PlanningContext): Promise<void> {
  await openModule(page, names.module);
  await openWorkItem(page, names.blocker);
  const initialRuns = await scratchRunIds(request);
  const creates: string[] = [];
  page.on("request", req => {
    if (req.url().endsWith("/graphql") && req.postDataJSON()?.operationName === "CreateTerminalSession") creates.push(req.postData()!);
  });
  await clearModuleLinkEventually(request, fixture.module.id);
  try {
    await page.reload();
    await expect(page.getByText("Select a module to view its stories.", { exact: true })).toBeVisible();
    await pressPlanningShortcut(page);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(await scratchRunIds(request)).toEqual(initialRuns);
    expect(creates).toEqual([]);
    await page.getByRole("tab", { name: names.module, exact: true }).last().click();
    const folder = page.getByRole("dialog", { name: "Module Folder", exact: true });
    await expect(folder).toBeVisible();
    await expect(page.getByRole("dialog", { name: "Prompt", exact: true })).toHaveCount(0);
    await expect(folder.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
    await folder.getByPlaceholder("Local folder (optional)").fill(fixture.folder);
    await folder.getByRole("button", { name: "Cancel", exact: true }).click();
    expect((await graphql(request, LoadModuleLinksDocument, {})).moduleLinks.nodes.some(row => row.moduleId.replace(/-/g, "") === fixture.module.id.replace(/-/g, ""))).toBe(false);
    await expect(page.getByRole("dialog")).toHaveCount(0);

    await page.getByRole("tab", { name: names.module, exact: true }).last().click();
    await expect(folder).toBeVisible();
    await folder.getByPlaceholder("Local folder (optional)").fill(fixture.folder);
    await folder.getByRole("button", { name: "Save", exact: true }).click();
    await expect(folder).toHaveCount(0);
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await pressPlanningShortcut(page);
    const prompt = page.getByRole("dialog", { name: "Prompt", exact: true });
    await expect(prompt).toBeVisible();
    expect((await graphql(request, LoadModuleLinksDocument, {})).moduleLinks.nodes.find(row => row.moduleId.replace(/-/g, "") === fixture.module.id.replace(/-/g, ""))?.path).toBe(fixture.folder);
    await prompt.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);

    await pressPlanningShortcut(page);
    await expect(prompt).toBeVisible();
    await expect(folder).toHaveCount(0);
    await prompt.getByRole("textbox").fill("Cancelled planning must not create a run.");
    await prompt.getByRole("button", { name: "Submit", exact: true }).click();
    const picker = page.getByRole("dialog", { name: "Select Agent" });
    await expect(picker.getByText("codex", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(picker).toHaveCount(0);
    expect(await scratchRunIds(request)).toEqual(initialRuns);
    expect(creates).toEqual([]);
    await page.reload();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    expect((await graphql(request, LoadModuleLinksDocument, {})).moduleLinks.nodes.find(row => row.moduleId.replace(/-/g, "") === fixture.module.id.replace(/-/g, ""))?.path).toBe(fixture.folder);
    expect(await scratchRunIds(request)).toEqual(initialRuns);
    expect(creates).toEqual([]);
  } finally {
    await selectModuleForProfile(request, fixture.project.id, fixture.module.id, fixture.folder);
  }
}

/** Empty planning input is allowed and still requires explicit provider choice. */
export async function planningBlankPrompt({ page, request }: PlanningContext): Promise<void> {
  await openModule(page, names.module);
  await pressPlanningShortcut(page);
  const prompt = page.getByRole("dialog", { name: "Prompt", exact: true });
  await expect(prompt.getByRole("textbox")).toHaveValue("");
  await expect(prompt.getByRole("button", { name: "Submit", exact: true })).toBeEnabled();
  await prompt.getByRole("button", { name: "Submit", exact: true }).click();
  const picker = page.getByRole("dialog", { name: "Select Agent" });
  await expect(picker.getByText("codex", { exact: true })).toBeVisible();
  const created = observeLaunch(page);
  await picker.getByText("codex", { exact: true }).click();
  const response = await created;
  expect(response.request().postDataJSON().variables).toMatchObject({ kind: "planning", prompt: "" });
  const envelope = await response.json();
  expect(envelope.errors).toBeUndefined();
  const runId = envelope.data.terminal_session.agent_run_id;
  try {
    await expect.poll(() => scratchRunIds(request)).toContain(runId);
  } finally {
    await completeFixture(runId);
  }
}

/** Provider activation is real Rust state; no successful response is manufactured. */
export async function planningEmptyProviders({ page, request }: PlanningContext): Promise<void> {
  const catalog = await getProviderCatalog(request);
  await graphql(request, UpdateProviderCatalogDocument, {
    activatedProviders: [], codexProfiles: catalog.codex_profiles,
    defaultProvider: null, defaultModel: null, defaultReasoning: null,
  });
  try {
    await openModule(page, names.module);
    const initialRuns = await scratchRunIds(request);
    const creates: string[] = [];
    page.on("request", req => {
      if (req.url().endsWith("/graphql") && req.postDataJSON()?.operationName === "CreateTerminalSession") creates.push(req.postData()!);
    });
    await pressPlanningShortcut(page);
    await page.getByRole("dialog", { name: "Prompt", exact: true }).getByRole("button", { name: "Submit", exact: true }).click();
    const picker = page.getByRole("dialog", { name: "Select Agent" });
    await expect(picker).toContainText("No activated providers");
    await expect(picker.getByRole("listitem")).toHaveCount(0);
    await page.keyboard.press("Enter");
    await expect(picker).toBeVisible();
    expect(await scratchRunIds(request)).toEqual(initialRuns);
    expect(creates).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(picker).toHaveCount(0);
    await configureCodexDefault(request);
    await page.reload();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await pressPlanningShortcut(page);
    await page.getByRole("dialog", { name: "Prompt", exact: true }).getByRole("button", { name: "Submit", exact: true }).click();
    await expect(picker.getByText("codex", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(picker).toHaveCount(0);
    expect(await scratchRunIds(request)).toEqual(initialRuns);
    expect(creates).toEqual([]);
  } finally {
    await graphql(request, UpdateProviderCatalogDocument, {
      activatedProviders: catalog.configurable_providers.filter(row => row.activated).map(row => row.slug),
      codexProfiles: catalog.codex_profiles,
      defaultProvider: catalog.global_default?.provider ?? null,
      defaultProfile: catalog.global_default?.profile ?? null,
      defaultModel: catalog.global_default?.model ?? null,
      defaultReasoning: catalog.global_default?.reasoning ?? null,
    });
  }
}
