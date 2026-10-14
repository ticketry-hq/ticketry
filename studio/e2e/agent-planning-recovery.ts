import { expect, type APIRequestContext, type Page, type Request } from "@playwright/test";
import { names, fixture, openFeatureModule as openModule } from "./work-items-migration-support";
import { graphql, openWorkItem } from "./support";
import { completeFixture, fixtureLaunchEvidence, observeLaunch } from "./agent-launch-support";
import { ScratchTerminalSessionsDocument } from "../src/features/agents/terminal/generated/terminalSessions.documents";

type PlanningFixtures = { page: Page; request: APIRequestContext };

async function choosePlanningProvider(page: Page, promptText: string): Promise<void> {
  await page.getByRole("button", { name: "Open Settings" }).focus();
  await page.keyboard.press("n");
  const prompt = page.getByRole("dialog", { name: "Prompt", exact: true });
  await expect(prompt).toBeVisible();
  await prompt.getByRole("textbox").fill(promptText);
  await prompt.getByRole("button", { name: "Submit", exact: true }).click();
  const picker = page.getByRole("dialog", { name: "Select Agent", exact: true });
  await expect(picker).toBeVisible();
  await picker.getByText("codex", { exact: true }).click();
  await expect(picker).toHaveCount(0);
}

async function planningSessions(request: APIRequestContext) {
  return (await graphql(request, ScratchTerminalSessionsDocument, {
    projectId: fixture.project.id,
    moduleId: fixture.module.id,
    limit: 25,
  })).terminal_sessions.sessions.filter(session => session.scope === "plan");
}

export async function planningCreateRecovery({ page, request }: PlanningFixtures): Promise<void> {
  await openModule(page, names.module);
  await openWorkItem(page, names.blocker);
  const original = await planningSessions(request);
  const refusedRequests: string[] = [];
  await page.route("**/graphql", async route => {
    const body = route.request().postDataJSON();
    if (body?.operationName === "CreateTerminalSession" && body.variables.kind === "planning") {
      refusedRequests.push(body.variables.clientRequestId);
      await route.fulfill({
        contentType: "application/json",
        body: JSON.stringify({ errors: [{ message: "forced N-key planning create refusal" }] }),
      });
    } else await route.continue();
  });
  try {
    await choosePlanningProvider(page, "Plan after a refused create");
    const alert = page.getByRole("alert").filter({ hasText: "Conversation did not start" });
    await expect(alert).toContainText("forced N-key planning create refusal");
    expect(refusedRequests).toHaveLength(1);
    expect(await planningSessions(request)).toEqual(original);
    // A failed create must remove its local placeholder, including when the
    // scratch workspace is currently hidden by the conversation action row.
    await expect(page.getByRole("tab", { name: /codex terminal/, includeHidden: true })).toHaveCount(0);
    await alert.getByRole("button", { name: "Dismiss", exact: true }).click();
    await expect(alert).toHaveCount(0);
  } finally {
    await page.unroute("**/graphql");
  }

  const recovered = observeLaunch(page);
  await choosePlanningProvider(page, "Retry N-key planning through the real adapter");
  const response = await recovered;
  const variables = response.request().postDataJSON().variables;
  expect(variables.kind).toBe("planning");
  expect(refusedRequests).not.toContain(variables.clientRequestId);
  const envelope = await response.json();
  expect(envelope.errors).toBeUndefined();
  const runId = envelope.data.terminal_session.agent_run_id;
  try {
    await fixtureLaunchEvidence(runId);
    await expect.poll(async () => (await planningSessions(request)).map(session => session.agent_run_id)).toContain(runId);
    await page.reload();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    expect((await planningSessions(request)).map(session => session.agent_run_id)).toContain(runId);
  } finally {
    await completeFixture(runId);
  }
}

export async function planningProviderReadRecovery({ page, request }: PlanningFixtures): Promise<void> {
  const original = await planningSessions(request);
  let refusedReads = 0;
  let planningCreates = 0;
  const countCreates = (request: Request) => {
    if (!request.url().endsWith("/graphql") || request.method() !== "POST") return;
    const body = request.postDataJSON();
    if (body?.operationName === "CreateTerminalSession" && body.variables.kind === "planning") planningCreates++;
  };
  page.on("request", countCreates);
  await page.route("**/graphql", async route => {
    if (route.request().postDataJSON()?.operationName === "WorkTrackerProjectOpen") {
      refusedReads++;
      await route.fulfill({
        contentType: "application/json",
        body: JSON.stringify({ errors: [{ message: "forced N-key bundled project/catalog read refusal" }] }),
      });
    } else await route.continue();
  });
  const openPicker = async () => {
    await page.getByRole("button", { name: "Open Settings" }).focus();
    await page.keyboard.press("n");
    const prompt = page.getByRole("dialog", { name: "Prompt", exact: true });
    await prompt.getByRole("textbox").fill("Planning needs a real activated-provider catalog");
    await prompt.getByRole("button", { name: "Submit", exact: true }).click();
    return page.getByRole("dialog", { name: "Select Agent", exact: true });
  };
  try {
    // ProjectOpen supplies the provider catalog as part of normal startup;
    // a standalone LoadProviderCatalog refusal is bypassed by its warm cache.
    // Refuse that whole real prerequisite, rather than fabricate partial data.
    const refused = page.waitForResponse(response => response.url().endsWith("/graphql")
      && response.request().postDataJSON()?.operationName === "WorkTrackerProjectOpen");
    await page.goto("/");
    const refusal = await refused;
    expect((await refusal.json()).errors).toEqual([
      expect.objectContaining({ message: "forced N-key bundled project/catalog read refusal" }),
    ]);
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expect(page.getByRole("tab", { name: names.module, exact: true })).toHaveCount(0);
    expect(refusedReads).toBeGreaterThan(0);
    // The failed prerequisite leaves no selected module; N cannot enter its
    // prompt/picker flow. There is currently no separate project-error banner.
    await page.getByRole("button", { name: "Open Settings" }).focus();
    await page.keyboard.press("n");
    await expect(page.getByRole("dialog", { name: "Prompt", exact: true })).toHaveCount(0);
    await expect(page.getByRole("dialog", { name: "Select Agent", exact: true })).toHaveCount(0);
    expect(planningCreates).toBe(0);
    expect(await planningSessions(request)).toEqual(original);

    await page.unroute("**/graphql");
    const recovered = page.waitForResponse(response => response.url().endsWith("/graphql")
      && response.request().postDataJSON()?.operationName === "WorkTrackerProjectOpen");
    await page.reload();
    expect((await (await recovered).json()).errors).toBeUndefined();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    const moduleTab = page.getByRole("tab", { name: names.module, exact: true }).last();
    await expect(moduleTab).toBeVisible();
    await moduleTab.click();
    await openWorkItem(page, names.blocker);
    const picker = await openPicker();
    await expect(picker.getByText("codex", { exact: true })).toBeVisible();
    await expect(picker).not.toContainText("Providers unavailable");
    await page.keyboard.press("Escape");
    await expect(picker).toHaveCount(0);
    expect(planningCreates).toBe(0);
    expect(await planningSessions(request)).toEqual(original);
  } finally {
    page.off("request", countCreates);
    await page.unroute("**/graphql");
  }
}
