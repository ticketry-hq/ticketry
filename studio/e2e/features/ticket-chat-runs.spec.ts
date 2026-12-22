import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, test, type Page, type Route } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { seedProject, cleanupWorkItemsFixture, fixture } from "../work-items-migration-support";
import { mockLiveTaskChat, mockTaskChatHistory, taskChatHistoryRow } from "../task-chat-history-support";
import { configureCodexDefault, createWorkItem, getWorkItem, openWorkItem } from "../support";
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

  test("reads a ticket's reopened chat durably without exposing an older ordinary ended chat",
    { tag: "@case-ticket-chat-history" }, async ({ page, request }) => {
      const item = await prepareLaunch(page, request, "chat history");
      await mockTaskChatHistory(page, item.id, [
        taskChatHistoryRow("ordinary-chat", "Ordinary prior chat"),
        taskChatHistoryRow("reopened-chat", "Reopened prior chat", {
          startedAt: "2026-12-08T09:10:00Z",
          reopenedAt: "2026-12-09T09:10:00Z",
          outsideActivityAt: "2026-12-09T09:10:00Z",
        }),
        taskChatHistoryRow("closed-chat", "Latest closed chat", {
          startedAt: "2026-12-08T09:30:00Z", closedAt: "2026-12-08T09:45:00Z",
          closedBy: "person", t3ThreadId: null,
        }),
      ]);
      await mockLiveTaskChat(page, item.id, item.id);
      await page.reload();
      const tabs = page.getByRole("tab", { name: `Chat for ${item.name}`, exact: true });
      await expect(tabs).toHaveCount(2);
      await expect(tabs.locator("[data-chat-outside-activity]")).toHaveAttribute("aria-label", "Active outside Ticketry");
      await expect(page.getByTestId("dormant-tabs-trigger")).toHaveCount(0);
  });

  // CDN-4087: the e2e stack has no chat host or run credential, so the
  // MCP call itself is proven in Rust (`mcp_acceptance delegation`). This
  // case shows what it leaves behind: a live task-scoped chat run on the
  // subtask opens as the subtask's own Chat tab, and neither ticket moves.
  test("opens a delegated subtask's chat as the subtask's own Chat tab", { tag: "@case-ticket-chat-delegated-subtask" }, async ({ page, request }) => {
    const parent = await prepareLaunch(page, request, "delegating parent");
    const subtask = await createWorkItem(request, fixture.project.id, {
      name: "Delegated subtask", parent_id: parent.id, issue_type_id: fixture.storyType.id,
    });
    await mockLiveTaskChat(page, subtask.id, fixture.module.id);
    await page.reload();
    await page.getByRole("treeitem", { name: new RegExp(parent.name) })
      .getByRole("button", { name: "Expand subtasks" }).click();
    await openWorkItem(page, subtask.name);
    await expect(page.getByRole("tab", { name: `Chat for ${subtask.name}`, exact: true })).toHaveCount(1);
    await openWorkItem(page, parent.name);
    await expect(page.getByRole("tab", { name: `Chat for ${parent.name}`, exact: true })).toHaveCount(0);
    expect((await getWorkItem(request, parent.id)).state_id).toBe(parent.state_id);
    expect((await getWorkItem(request, subtask.id)).state_id).toBe(subtask.state_id);
  });

  test("names the terminal beside Run item and sends no host for the default",{ tag: "@case-ticket-chat-run-item-host" }, async ({ page, request }) => {
    const item = await prepareLaunch(page, request, "chat host chip");
    const runItem = page.getByRole("button", { name: "Run item", exact: true });
    // The browser has no chat host: every run there is a terminal run.
    await expect(runItem).toHaveAccessibleDescription("Terminal");
    const response = observeLaunch(page);
    await runItem.click();
    const launched = await response;
    expect(launched.request().postDataJSON().variables).not.toHaveProperty("host");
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

  // CDN-3634: with a running chat, Run item sends the state's prompt into it,
  // and sends nothing when the chat already has it since the last move. The
  // e2e stack has no chat host, so the adapter's chat-aware route answers
  // here as Rust would.
  test("sends the state's prompt into the running chat once, and says when it already went", { tag: "@case-ticket-chat-run-item-follow-up" }, async ({ page, request }) => {
    await page.route("**/runtime-configuration", (route) => route.fulfill({
      contentType: "application/json",
      body: JSON.stringify({ chatHost: true }),
    }));
    const answers = ["sent_to_chat", "already_sent"];
    const sent: unknown[] = [];
    await page.route("**/run-item", (route) => {
      sent.push(route.request().postDataJSON());
      return route.fulfill({
        contentType: "application/json",
        body: JSON.stringify({ agent_run_id: "chat-run-e2e", delivery: answers.shift() }),
      });
    });
    const item = await prepareLaunch(page, request, "chat follow-up");
    const runItem = page.getByRole("button", { name: "Run item", exact: true });

    await runItem.click();
    await expect(page.getByText("Sent this state's prompt to the running chat.")).toBeVisible();
    await expect(runItem).not.toHaveAttribute("aria-disabled", "true");
    await runItem.click();
    await expect(page.getByText(
      "Nothing sent: the running chat already has this state's prompt since the ticket last moved.",
    )).toBeVisible();

    // The main part sends no host; Rust decides what the press does.
    expect(sent).toEqual([{ issueId: item.id }, { issueId: item.id }]);
    await expect(page.getByText("Agent run started.")).toHaveCount(0);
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
