import { checkoutBlocked, cloneFailed, mockBoardFolderRuntime, pushFailed } from "../board-folder-support";
import { tmpdir } from "node:os";
import { exerciseMultipleTicketChats } from "../ticket-chats-support";
import { createWorkItem, openWorkItem } from "../support";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, test, type Page, type Route } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { fixture, names, seedProject, cleanupWorkItemsFixture } from "../work-items-migration-support";
import { configureCodexDefault } from "../support";
import { prepareLaunch, observeLaunch, assertTaskLaunch } from "../agent-launch-support";

// The e2e stack runs no chat host, so Rust always resolves a ticket run to
// the terminal there. The refusal cases answer the first launch request
// themselves with the refusal a chat host would give, and let the way out
// reach the real stack.

async function refuseOnce(
  page: Page,
  operation: string,
  answers: ((route: Route) => Promise<void>)[],
): Promise<Record<string, unknown>[]> {
  const sent: Record<string, unknown>[] = [];
  await page.route("**/graphql", async (route) => {
    const body = route.request().postDataJSON();
    if (body?.operationName !== operation) {
      await route.fallback();
      return;
    }
    sent.push(body.variables);
    const answer = answers.shift();
    if (answer) await answer(route);
    else await route.fallback();
  });
  return sent;
}

function launchRefused(code: string) {
  return (route: Route) => route.fulfill({
    contentType: "application/json",
    body: JSON.stringify({ errors: [{ message: code, extensions: { code } }] }),
  });
}

function runNowRefused(code: string, detail: string) {
  return (route: Route) => route.fulfill({
    contentType: "application/json",
    body: JSON.stringify({
      data: {
        run_now: {
          __typename: "RunNowPayload",
          target_id: route.request().postDataJSON().variables.idOrKey,
          code,
          detail,
          remedy: null,
          committed_state: null,
          committed_issue_type: null,
          run: null,
        },
      },
    }),
  });
}

featureSuite("ticket-chat-runs", { isolation: "case" }, () => {
  test.beforeEach(() => { test.setTimeout(60_000); });
  test.beforeAll(async ({ request }) => {
    await seedProject(request); await configureCodexDefault(request);
    await writeFile(join(process.env.TICKETRY_E2E_PROVIDER_DIR!, "agent-control.json"), JSON.stringify({ mode: "success" }));
  });
  test.afterAll(async () => { await cleanupWorkItemsFixture(); });

  test("keeps each ticket chat and ends only the selected run", { tag: "@case-ticket-chat-multiple" }, async ({ page, request }) => {
    const task = await createWorkItem(request, fixture.project.id, {
      name: "Several live chats", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id,
    });
    await exerciseMultipleTicketChats(page, {
      projectId: fixture.project.id, moduleId: fixture.module.id, moduleName: names.module,
      taskId: task.id, taskName: task.name,
      closeTicket: true,
    });
  });

  test("shows the owning Mac and its last known chat status", { tag: "@case-ticket-chat-remote-owner" }, async ({ page, request }) => {
    const task = await createWorkItem(request, fixture.project.id, {
      name: "Remote chat status", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id,
    });
    await exerciseMultipleTicketChats(page, {
      projectId: fixture.project.id, moduleId: fixture.module.id, moduleName: names.module,
      taskId: task.id, taskName: task.name, remoteWorkflow: true,
    });
  });

  test("opens a fresh chat beside the remote original and offers conflict recovery", { tag: "@case-ticket-chat-move" }, async ({ page, request }) => {
    const runtime = await mockBoardFolderRuntime(page, {
      loseMoveReply: true, failFirstClone: true, sendRefusals: ["consent", "push", "checkout"],
    });
    const path = await mkdtemp(join(tmpdir(), "ticketry-move-checkout-"));
    try {
      const task = await createWorkItem(request, fixture.project.id, {
        name: "Move this chat", parent_id: fixture.module.id, issue_type_id: fixture.storyType.id,
      });
      await exerciseMultipleTicketChats(page, {
        projectId: fixture.project.id, moduleId: fixture.module.id, moduleName: names.module,
        taskId: task.id, taskName: task.name, remoteWorkflow: true,
        exerciseMove: async (workflow, added, publishMove) => {
          await workflow.click();
          await page.getByRole("button", { name: "Move here" }).click();
          const confirm = page.getByRole("dialog", { name: "Move chat to Laptop?" });
          await expect(confirm).toContainText("The original chat stops and remains readable.");
          await expect(confirm.getByRole("button", { name: "Cancel" })).toBeFocused();
          await page.keyboard.press("Escape");
          await expect(confirm).toHaveCount(0);
          await expect(page.getByRole("button", { name: "Move here" })).toBeFocused();
          expect(runtime.moves).toEqual([]);
          await page.getByRole("button", { name: "Move here" }).click();
          await confirm.getByRole("button", { name: "Choose folder" }).click();
          const dialog = page.getByRole("dialog", { name: "Choose a folder to finish moving" });
          await dialog.getByRole("textbox", { name: "Module folder" }).fill(path);
          await dialog.getByRole("button", { name: "Use existing checkout" }).click();
          await expect(dialog.getByRole("alert")).toContainText("not a checkout");
          expect(runtime.moves).toEqual([]);
          // Clone failed: the reason shows, the folder is kept and Clone can be retried.
          const clone = dialog.getByRole("button", { name: "Clone repository" });
          await clone.click();
          await expect(dialog.getByRole("alert")).toHaveText(cloneFailed);
          await expect(dialog.getByRole("textbox", { name: "Module folder" })).toHaveValue(path);
          await expect(clone).toBeEnabled();
          expect(runtime.preparations.at(-1)).toMatchObject({ path, mode: "clone" });
          expect(runtime.moves).toEqual([]);
          await clone.click();
          await expect(page.getByText(/Move outcome pending/)).toBeVisible();
          await expect(page.getByText(/still running on its original Mac/)).toHaveCount(0);

          await page.reload();
          await page.getByRole("tab", { name: names.module, exact: true }).click();
          await openWorkItem(page, task.name);
          await workflow.click();
          await page.getByRole("button", { name: "Retry Move" }).click();
          await expect(page.getByText("Fresh chat started on Laptop.")).toBeVisible();
          expect(runtime.preparations.at(-1)).toMatchObject({ path, mode: "clone" });
          expect(runtime.moves).toHaveLength(2);
          expect(runtime.moves[0]).toMatchObject({
            runId: "board:mini:20000000000040008000000000000001", destinationMacId: "laptop",
          });
          expect(runtime.moves[0]?.operationId).toMatch(/^[a-f0-9-]{36}$/);
          expect(runtime.moves[1]).toEqual(runtime.moves[0]);

          await publishMove();
          const fresh = page.getByRole("tab", { name: `Chat 00000003 · Workflow for ${task.name}`, exact: true });
          await expect(fresh).toHaveAttribute("aria-selected", "true");
          await expect(added).toBeVisible();
          await expect(workflow).toHaveAttribute("title", /\(ended\)/);
          await expect(page.getByRole("button", { name: /^End chat: Chat 00000003/ })).toBeVisible();
          await workflow.click();
          await expect(workflow).toHaveAttribute("aria-selected", "true");
          await expect(page.getByText("Fresh chat started on Laptop.")).toBeVisible();

          await added.click();
          await page.getByRole("button", { name: "Send to Mini" }).click();
          await page.getByRole("dialog", { name: "Move chat to Mini?" }).getByRole("button", { name: "Move chat", exact: true }).click();
          const refusal = page.getByRole("alert").filter({ hasText: "Mini no longer accepts launches from other Macs." });
          await expect(refusal).toHaveText("Mini no longer accepts launches from other Macs. The chat is still running on its original Mac.");
          const refusedSend = runtime.moves.at(-1);
          expect(refusedSend).toMatchObject({ destinationMacId: "mini" });
          await page.getByRole("button", { name: "Send to Mini" }).click();
          await expect(page.getByRole("alert").filter({ hasText: pushFailed })).toHaveText(
            `${pushFailed} The chat is still running on its original Mac.`,
          );
          expect(runtime.moves.at(-1)).toEqual(refusedSend);
          await page.getByRole("button", { name: "Send to Mini" }).click();
          const blocked = page.getByRole("alert").filter({ hasText: checkoutBlocked });
          await expect(blocked).toBeVisible();
          await expect(page.getByRole("button", { name: "Send to Mini" })).toBeDisabled();
          expect(runtime.moves.at(-1)).toEqual(refusedSend);
          await blocked.getByRole("button", { name: "Retry Move" }).click();
          await expect(page.getByRole("alert").filter({ hasText: "Both Macs changed" })).toContainText("original Mac");
          expect(runtime.moves.at(-1)).toEqual(refusedSend);
          await expect(added).toHaveAttribute("aria-selected", "true");
          await expect(fresh).toBeVisible();
          await page.getByRole("button", { name: "Start a local chat to resolve" }).click();
          await expect.poll(() => runtime.prompts[0]).toMatch(/Laptop.*Mini/);
        },
      });
    } finally {
      await rm(path, { recursive: true, force: true });
    }
  });

  test("names the terminal beside Run item and sends no host for the default", { tag: "@case-ticket-chat-run-item-host" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat host chip");
    const runItem = page.getByRole("button", { name: "Run item", exact: true });
    // The browser has no chat host: every run there is a terminal run.
    await expect(runItem).toHaveAccessibleDescription("Terminal");
    const response = observeLaunch(page);
    await runItem.click();
    const launched = await response;
    expect(launched.request().postDataJSON().variables).not.toHaveProperty("host");
    expect(launched.request().postDataJSON().variables).not.toHaveProperty("chatEnvironmentId");
    expect((await launched.json()).errors).toBeUndefined();
    await assertTaskLaunch(page, request, item.id);
  });

  test("offers only ways out that can pass when Chat refuses Run item", { tag: "@case-ticket-chat-run-item-refusal" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat refusal");
    const sent = await refuseOnce(page, "CreateTerminalSession", [
      launchRefused("chat_host_unavailable"),
      launchRefused("chat_profile_unsupported"),
    ]);
    await page.getByRole("button", { name: "Run item", exact: true }).click();

    const hostDown = page.getByRole("alert").filter({ hasText: "Agent run could not be started" });
    await expect(hostDown).toContainText("Chat host is not running.");
    await expect(hostDown.getByRole("button", { name: "Retry" })).toBeVisible();
    await hostDown.getByRole("button", { name: "Retry" }).click();
    await expect(hostDown).toHaveCount(0);

    const profile = page.getByRole("alert").filter({ hasText: "Codex profile" });
    await expect(profile).toContainText("This stage uses a Codex profile, which Chat cannot run.");
    await expect(profile.getByRole("button", { name: "Retry" })).toHaveCount(0);
    const response = observeLaunch(page);
    await profile.getByRole("button", { name: "Run in terminal" }).click();
    expect((await (await response).json()).errors).toBeUndefined();
    expect(sent).toHaveLength(3);
    await expect(page.getByText("Agent run started.")).toBeVisible();
    await assertTaskLaunch(page, request, item.id);
  });

  test("explains a closed ticket launch refusal without offering a host change or retry", { tag: "@case-ticket-chat-run-closed-refusal" }, async ({ page, request }) => {
    await prepareLaunch(page, request, "closed ticket refusal");
    const sent = await refuseOnce(page, "CreateTerminalSession", [launchRefused("ticket_closed")]);
    await page.getByRole("button", { name: "Run item", exact: true }).click();

    const alert = page.getByRole("alert").filter({ hasText: "This ticket is closed." });
    await expect(alert).toContainText("Move it to an open state to start an agent.");
    await expect(alert.getByRole("button", { name: "Retry" })).toHaveCount(0);
    await expect(alert.getByRole("button", { name: "Run in terminal" })).toHaveCount(0);
    await expect(page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name: /codex.*terminal/ })).toHaveCount(0);
    await alert.getByRole("button", { name: "Dismiss" }).click();
    await expect(alert).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });

  test("keeps the Story in Ideas when Chat refuses Run now, and runs it on the terminal", { tag: "@case-ticket-chat-run-now-refusal" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat run now");
    const sent = await refuseOnce(page, "RunWorkTrackerWorkItemNow", [
      runNowRefused("chat_provider_unsupported", "provider gemini"),
    ]);
    await page.getByRole("button", { name: "Run now", exact: true }).click();

    const refused = page.getByRole("alert").filter({ hasText: "Run now could not be started" });
    await expect(refused).toContainText(
      "Chat runs only Claude and Codex agents; this stage uses another provider.",
    );
    await expect(page.getByTestId("status-row")).toContainText("Ideas");
    expect(sent[0]).not.toHaveProperty("host");

    const response = observeLaunch(page, "RunWorkTrackerWorkItemNow");
    await refused.getByRole("button", { name: "Run in terminal" }).click();
    expect((await (await response).json()).errors).toBeUndefined();
    expect(sent[1]).toMatchObject({ host: "terminal" });
    await expect(page.getByTestId("status-row")).toContainText("Implement");
    await assertTaskLaunch(page, request, item.id);
  });

  test("dismisses a Chat refusal without sending anything", { tag: "@case-ticket-chat-refusal-dismiss" }, async ({ page, request }) => {
    await prepareLaunch(page, request, "chat dismiss");
    const sent = await refuseOnce(page, "CreateTerminalSession", [
      launchRefused("chat_host_unavailable"),
    ]);
    await page.getByRole("button", { name: "Run item", exact: true }).click();
    const refused = page.getByRole("alert").filter({ hasText: "Chat host is not running." });
    await expect(refused).toBeVisible();
    await refused.getByRole("button", { name: "Dismiss" }).click();
    await expect(refused).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });
});
