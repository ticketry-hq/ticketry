import { realpath } from "node:fs/promises";
import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { completeFixture, fixtureLaunchEvidence, observeLaunch } from "./agent-launch-support";
import { graphql, openWorkItem } from "./support";
import { fixture, names, openFeatureModule } from "./work-items-migration-support";
import {
  ScratchTerminalSessionsDocument,
  TaskTerminalSessionsDocument,
} from "../src/features/agents/terminal/generated/terminalSessions.documents";

/** Browser N-key commitment, with the disposable executable and real Rust reads. */
export async function planningCommitmentAndReload({ page, request }: {
  page: Page;
  request: APIRequestContext;
}): Promise<void> {
  await openFeatureModule(page, names.module);
  await openWorkItem(page, names.blocker);
  const promptText = "Plan a browser acceptance journey\nKeep its identity after reload.";
  const scratchSessions = async () => (await graphql(request, ScratchTerminalSessionsDocument, {
    projectId: fixture.project.id, moduleId: fixture.module.id, limit: 25,
  })).terminal_sessions.sessions;
  const taskSessions = async () => (await graphql(request, TaskTerminalSessionsDocument, {
    taskId: fixture.blocker.id, limit: 25,
  })).terminal_sessions.sessions;
  const originalScratch = await scratchSessions();
  const originalTask = await taskSessions();

  await page.getByRole("button", { name: "Open Settings" }).focus();
  await page.keyboard.press("n");
  const prompt = page.getByRole("dialog", { name: "Prompt" });
  await expect(prompt).toBeVisible();
  await prompt.getByRole("textbox").fill(promptText);
  await prompt.getByRole("button", { name: "Submit" }).click();
  const picker = page.getByRole("dialog", { name: "Select Agent" });
  await expect(picker.getByText("codex", { exact: true })).toBeVisible();
  // The prompt and provider choice are pending intent until the provider commits.
  expect(await scratchSessions()).toEqual(originalScratch);
  expect(await taskSessions()).toEqual(originalTask);

  const launched = observeLaunch(page);
  await picker.getByText("codex", { exact: true }).click();
  const response = await launched;
  expect(response.request().postDataJSON().variables).toMatchObject({
    kind: "planning", provider: "codex", prompt: promptText,
    projectId: fixture.project.id, moduleId: fixture.module.id,
    issueId: fixture.module.id, targetId: fixture.module.id,
    workingDirectoryIdentity: `module:${fixture.module.id.replace(/-/g, "")}`,
  });
  const envelope = await response.json();
  expect(envelope.errors).toBeUndefined();
  const committed = envelope.data.terminal_session;
  const runId = committed.agent_run_id;
  expect(runId).toEqual(expect.any(String));
  expect(committed).toMatchObject({
    scope: "plan", module_id: fixture.module.id,
    agent_run: { id: runId, agent: "codex" },
  });
  await expect(picker).toHaveCount(0);

  try {
    const provider = await fixtureLaunchEvidence(runId);
    expect(await realpath(provider.cwd)).toBe(await realpath(fixture.folder));
    await expect.poll(async () => (await scratchSessions()).map(row => row.agent_run_id)).toContain(runId);
    expect(await scratchSessions()).toHaveLength(originalScratch.length + 1);
    expect(await taskSessions()).toEqual(originalTask);
    const viewer = page.locator(`[data-terminal-run-id="${runId}"]`);
    // Observed browser restriction: N commits the real planning run but its
    // scratch selection has no planning row, so the mounted viewer is hidden.
    // This case proves commitment and durable identity, not a visible terminal.
    await expect(viewer).toHaveCount(1);
    await expect(viewer).toBeHidden();
    await expect(viewer.getByTestId("terminal-host")).toHaveCount(1);

    // Keep the provider alive while reloading: live-only reads cannot prove a
    // terminated run is restored, and a local placeholder has no durable id.
    await page.reload();
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await expect.poll(async () => (await scratchSessions()).filter(row => row.agent_run_id === runId))
      .toEqual([committed]);
    expect(await scratchSessions()).toHaveLength(originalScratch.length + 1);
    expect(await taskSessions()).toEqual(originalTask);
  } finally {
    await completeFixture(runId);
  }
}
