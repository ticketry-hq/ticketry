import { expect, test, type Page } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { createConversationModule, fixtureConversation, observeConversationLaunch, releaseConversation, removeConversationModule } from "../conversation-support";

const ORIGIN = "http://127.0.0.1:3773";
const ENVIRONMENT = "env-e2e";

// The adapter reads TICKETRY_AGENT_CHAT_DEV once at startup, before any run of
// this suite exists, so the suite answers `/agent-chat-dev` itself with the
// launched run's id. Everything else (launch, tabs, terminal) is the real stack.
async function serveChatEndpoint(page: Page, reply: { status: number; threads?: Record<string, string> }) {
  await page.route("**/agent-chat-dev", (route) => reply.status === 200
    ? route.fulfill({ contentType: "application/json", body: JSON.stringify({ origin: ORIGIN, environmentId: ENVIRONMENT, threads: reply.threads ?? {} }) })
    : route.fulfill({ status: reply.status, body: "" }));
}

featureSuite("agent-chat", { isolation: "case" }, () => {
  let context: Awaited<ReturnType<typeof createConversationModule>>;
  let runId: string;

  async function openConversation(page: Page, search: string) {
    await page.goto(`/${search}`);
    const module = page.getByRole("tab", { name: context.module.name, exact: true });
    await module.click();
    await expect(module).toHaveAttribute("aria-selected", "true");
    const row = page.locator(`[data-task-id="__instant_run__:${runId}"]`);
    await row.click();
    await expect(row).toHaveAttribute("aria-selected", "true");
    return page.getByRole("tablist", { name: "Workspace tabs" });
  }

  test.beforeEach(async ({ request, page }) => {
    context = await createConversationModule(request);
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    ({ runId } = await observeConversationLaunch(page, () => page.getByRole("treeitem", { name: /^New conversation/ }).click()));
    await expect.poll(() => fixtureConversation(runId)).toMatchObject({ runId });
  });
  test.afterEach(async () => {
    if (runId) await releaseConversation(runId);
    if (context) await removeConversationModule(context.folder);
  });

  test("offers a chat tab beside the run's terminal and links to the thread", { tag: "@case-agent-chat-browser-link" }, async ({ page }) => {
    await serveChatEndpoint(page, { status: 200, threads: { [runId]: "thread-e2e" } });
    const tabs = await openConversation(page, "?agent-chat=1");
    const all = tabs.getByRole("tab");
    await expect(all).toHaveCount(2);
    await expect(all.nth(0)).toHaveAccessibleName(/terminal$/);
    const chat = all.nth(1);
    await expect(chat).toHaveAccessibleName(/^Chat for /);
    await expect(all.nth(0)).toHaveAttribute("aria-selected", "true");

    await chat.click();
    await expect(chat).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("status").filter({ hasText: "Chat opens in the browser" })).toBeVisible();
    const link = page.getByRole("link", { name: "Open this chat" });
    await expect(link).toHaveAttribute("href", `${ORIGIN}/${ENVIRONMENT}/thread-e2e`);
    await expect(link).toHaveAttribute("target", "_blank");
    await expect(link).toHaveAttribute("rel", "noopener noreferrer");
    // The run's terminal stays attached underneath, hidden.
    await expect(page.getByTestId("terminal-host-wrapper")).toBeHidden();
    await expect(page.locator(`[data-testid="retained-terminal-viewer"][data-terminal-run-id="${runId}"]`)).toHaveCount(1);

    // Command-arrow walks terminal ⇄ chat like any other pair of tabs.
    await page.keyboard.press("Meta+ArrowLeft");
    await expect(all.nth(0)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Meta+ArrowRight");
    await expect(chat).toHaveAttribute("aria-selected", "true");

    // The chat tab is never restored on its own: a reload lands on the terminal.
    await page.reload();
    const row = page.locator(`[data-task-id="__instant_run__:${runId}"]`);
    await expect(row).toHaveAttribute("aria-selected", "true");
    await expect(all).toHaveCount(2);
    await expect(all.nth(0)).toHaveAttribute("aria-selected", "true");
    await expect(all.nth(1)).toHaveAttribute("aria-selected", "false");
  });

  test("closes only the chat tab and returns to the running terminal", { tag: "@case-agent-chat-close" }, async ({ page }) => {
    await serveChatEndpoint(page, { status: 200, threads: { [runId]: "thread-e2e" } });
    const tabs = await openConversation(page, "?agent-chat=1");
    const chat = tabs.getByRole("tab", { name: /^Chat for / });
    await chat.click();
    await expect(chat).toHaveAttribute("aria-selected", "true");
    await page.getByRole("button", { name: /^Close chat for / }).click();
    await expect(chat).toHaveCount(0);
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(tabs.getByRole("tab")).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
    expect(await fixtureConversation(runId)).toMatchObject({ runId });

    // Command-W from the chat tab closes the chat, never the run.
    await page.reload();
    await chat.click();
    await expect(chat).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Meta+w");
    await expect(chat).toHaveCount(0);
    await expect(tabs.getByRole("tab")).toHaveAttribute("aria-selected", "true");
    expect(await fixtureConversation(runId)).toMatchObject({ runId });
  });

  test("offers no chat tab without the gate, a thread or an endpoint", { tag: "@case-agent-chat-unavailable" }, async ({ page }) => {
    await serveChatEndpoint(page, { status: 200, threads: { [runId]: "thread-e2e" } });
    let tabs = await openConversation(page, "");
    await expect(tabs.getByRole("tab")).toHaveCount(1);

    await page.unroute("**/agent-chat-dev");
    await serveChatEndpoint(page, { status: 200, threads: { "another-run": "thread-other" } });
    tabs = await openConversation(page, "?agent-chat=1");
    await expect(tabs.getByRole("tab")).toHaveCount(1);

    await page.unroute("**/agent-chat-dev");
    await serveChatEndpoint(page, { status: 404 });
    tabs = await openConversation(page, "?agent-chat=1");
    await expect(tabs.getByRole("tab")).toHaveCount(1);
  });

  test("keeps the terminal when the chat endpoint fails", { tag: "@case-agent-chat-endpoint-error" }, async ({ page }) => {
    await serveChatEndpoint(page, { status: 500 });
    const tabs = await openConversation(page, "?agent-chat=1");
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(tabs.getByRole("tab")).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
  });
});
