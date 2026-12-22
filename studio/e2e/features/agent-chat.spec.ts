import { expect, test, type Page, type Route } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { createConversationModule, fixtureConversation, observeConversationLaunch, releaseConversation, removeConversationModule } from "../conversation-support";
import { chatHostCases, hostedRow, mockChatHost } from "../chat-host-support";
import { chatHostInstallCases } from "../chat-host-install-support";
import { chordsSeenByT3, openT3ThreadFixture } from "../t3-details-card-support";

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

const LIVE_CHAT = "chat-e2e-live";
const ENDED_CHAT = "chat-e2e-ended";

// One time per run of the suite: a real mark keeps its time across reads.
const MARKED_AT = new Date().toISOString();

// No T3 sidecar runs in the e2e stack, so the suite adds two chat-hosted rows
// (one live, one ended with outside activity) to the module's real ticket
// list, and answers the acknowledge, end and close patches itself, counting
// the calls. The first close is refused; a closed chat stays in the answer,
// flagged closed, as the server lists it.
async function serveHostedChats(page: Page, moduleId: string) {
  const acknowledged: string[] = [];
  const ends: string[] = [];
  const closes: string[] = [];
  const closed = new Set<string>();
  let refuseClose = true;
  // When set, the next close waits for the test to release it.
  let heldClose: Promise<void> | null = null;
  let outsideActivity = true;
  // The first End is refused, as a database error would be; the next ends the live chat.
  let refuseEnd = true;
  let liveEnded = false;
  const handler = async (route: Route) => {
    const body = route.request().postDataJSON();
    if (body?.operationName === "EndChatConversation") {
      ends.push(body.variables.id);
      if (refuseEnd) {
        refuseEnd = false;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture end refused" }] }) });
        return;
      }
      liveEnded = true;
      await route.fulfill({ contentType: "application/json", body: JSON.stringify({ data: { update_agent_run: { __typename: "AgentRuns", id: body.variables.id, status: "terminated", endedAt: MARKED_AT } } }) });
      return;
    }
    if (body?.operationName === "CloseChatConversation") {
      const id: string = body.variables.id;
      closes.push(id);
      if (refuseClose) {
        refuseClose = false;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture close refused" }] }) });
        return;
      }
      if (heldClose) {
        const held = heldClose;
        heldClose = null;
        await held;
      }
      closed.add(id);
      if (id === LIVE_CHAT) liveEnded = true;
      await route.fulfill({ contentType: "application/json", body: JSON.stringify({ data: { update_agent_run: { __typename: "AgentRuns", id, status: "terminated", endedAt: MARKED_AT, closedAt: MARKED_AT } } }) });
      return;
    }
    if (body?.operationName === "AcknowledgeChatOutsideActivity") {
      acknowledged.push(body.variables.id);
      outsideActivity = false;
      await route.fulfill({ contentType: "application/json", body: JSON.stringify({ data: { update_agent_run: { __typename: "AgentRuns", id: body.variables.id, status: "terminated" } } }) });
      return;
    }
    if (body?.operationName !== "InstantRunTickets" || body.variables?.moduleId !== moduleId) {
      await route.fallback();
      return;
    }
    const response = await route.fetch();
    const envelope = await response.json();
    const closedAt = (id: string) => (closed.has(id) ? MARKED_AT : null);
    const ended = hostedRow(ENDED_CHAT, "Ended hosted chat", { endedAt: MARKED_AT, outsideActivityAt: outsideActivity ? MARKED_AT : null, closedAt: closedAt(ENDED_CHAT) });
    const live = hostedRow(LIVE_CHAT, "Live hosted chat", { endedAt: liveEnded ? MARKED_AT : null, closedAt: closedAt(LIVE_CHAT) });
    envelope.data.tickets = liveEnded
      ? [...envelope.data.tickets, live, ended]
      : [live, ...envelope.data.tickets, ended];
    await route.fulfill({ response, json: envelope });
  };
  await page.route("**/graphql", handler);
  const holdNextClose = (): (() => void) => {
    let release!: () => void;
    heldClose = new Promise<void>((resolve) => { release = resolve; });
    return release;
  };
  return { acknowledged, ends, closes, holdNextClose };
}

featureSuite("agent-chat", { isolation: "case" }, () => {
  let context: Awaited<ReturnType<typeof createConversationModule>>;
  let runId: string;

  async function openModuleTab(page: Page) {
    await page.goto("/");
    const module = page.getByRole("tab", { name: context.module.name, exact: true });
    await module.click();
    await expect(module).toHaveAttribute("aria-selected", "true");
  }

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

    // A development chat is remembered as its run's terminal: a reload lands
    // on that run's own session, with the chat tab beside it.
    await page.reload();
    const row = page.locator(`[data-task-id="__instant_run__:${runId}"]`);
    await expect(row).toHaveAttribute("aria-selected", "true");
    await expect(all).toHaveCount(2);
    await expect(all.nth(0)).toHaveAttribute("aria-selected", "true");
    await expect(all.nth(1)).toHaveAttribute("aria-selected", "false");
  });

  test("opens a hosted chat on its own, switches with a terminal Conversation, restores it and reopens an ended one", { tag: "@case-agent-chat-hosted" }, async ({ page }) => {
    const hosted = await serveHostedChats(page, context.module.id);
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const tabs = page.getByRole("tablist", { name: "Workspace tabs" });
    const liveRow = page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`);
    const endedRow = page.locator(`[data-task-id="__instant_run__:${ENDED_CHAT}"]`);
    const terminalRow = page.locator(`[data-task-id="__instant_run__:${runId}"]`);

    // The hosted chat is its Conversation's only tab: no terminal; it closes.
    await liveRow.click();
    await expect(liveRow).toHaveAttribute("aria-selected", "true");
    const liveChat = tabs.getByRole("tab", { name: "Chat for Live hosted chat" });
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(liveChat).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("button", { name: "Close chat for Live hosted chat" })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Hosted chats open in the desktop app." })).toBeVisible();

    // Switch terminal ⇄ chat through the rows.
    await terminalRow.click();
    await expect(terminalRow).toHaveAttribute("aria-selected", "true");
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(tabs.getByRole("tab")).toHaveAccessibleName(/terminal$/);
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
    await liveRow.click();
    await expect(liveChat).toHaveAttribute("aria-selected", "true");
    expect(await fixtureConversation(runId)).toMatchObject({ runId });

    // A restart reopens the hosted chat.
    await page.reload();
    await expect(liveRow).toHaveAttribute("aria-selected", "true");
    await expect(liveChat).toHaveAttribute("aria-selected", "true");

    // An ended chat is listed after the live rows, marked ended with outside
    // activity, and reopens readable; opening it acknowledges the activity once.
    await expect(endedRow.locator("[data-conversation-ended]")).toContainText("Ended");
    await expect(endedRow.getByRole("img", { name: "Active outside Ticketry" })).toBeVisible();
    await endedRow.click();
    const endedChat = tabs.getByRole("tab", { name: "Chat for Ended hosted chat" });
    await expect(endedChat).toHaveAttribute("aria-selected", "true");
    await expect(endedChat).toHaveAttribute("title", /\(ended\)$/);
    await expect.poll(() => hosted.acknowledged).toEqual([ENDED_CHAT]);
    await expect(endedRow.getByRole("img", { name: "Active outside Ticketry" })).toHaveCount(0);
    await expect(endedRow.locator("[data-conversation-ended]")).toContainText("Ended");
  });

  test("ends a live hosted chat after asking, keeps a refused end for retry, and lists it ended", { tag: "@case-agent-chat-end" }, async ({ page }) => {
    const hosted = await serveHostedChats(page, context.module.id);
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const liveRow = page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`);
    const terminalRow = page.locator(`[data-task-id="__instant_run__:${runId}"]`);

    // End is offered on the selected live chat only, never on a terminal Conversation.
    await terminalRow.click();
    await expect(page.getByRole("button", { name: /^End chat: / })).toHaveCount(0);
    await liveRow.click();
    await expect(liveRow).toHaveAttribute("aria-selected", "true");

    // The keyboard reaches End like Rename: Tab from the title, Enter asks, Escape cancels.
    await liveRow.getByRole("button", { name: "Rename conversation: Live hosted chat" }).focus();
    await page.keyboard.press("Tab");
    await expect(liveRow.getByRole("button", { name: "End chat: Live hosted chat" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(liveRow.getByRole("button", { name: "End chat", exact: true })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(liveRow).toBeFocused();
    await expect(liveRow).toHaveAttribute("aria-selected", "true");

    // Keep cancels and sends nothing.
    await liveRow.getByRole("button", { name: "End chat: Live hosted chat" }).click();
    await expect(liveRow.getByRole("button", { name: "End chat", exact: true })).toBeFocused();
    await liveRow.getByRole("button", { name: "Keep", exact: true }).click();
    await expect(liveRow).toBeFocused();
    expect(hosted.ends).toEqual([]);

    // A refused end stays on the row with Retry, which takes the keyboard.
    // Moving the selection away does not make the refusal disappear.
    await liveRow.getByRole("button", { name: "End chat: Live hosted chat" }).click();
    await liveRow.getByRole("button", { name: "End chat", exact: true }).click();
    await expect(liveRow.getByRole("alert")).toContainText("Not ended");
    await expect(liveRow.getByRole("button", { name: "Retry ending Live hosted chat" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(liveRow).not.toHaveAttribute("aria-selected", "true");
    await expect(liveRow.getByRole("alert")).toContainText("Not ended");
    await page.keyboard.press("ArrowUp");
    await expect(liveRow).toHaveAttribute("aria-selected", "true");
    await expect(liveRow.getByRole("alert")).toContainText("Not ended");
    await liveRow.getByRole("button", { name: "Retry ending Live hosted chat" }).click();
    await expect.poll(() => hosted.ends).toEqual([LIVE_CHAT, LIVE_CHAT]);
    await expect(liveRow.locator("[data-conversation-ended]")).toContainText("Ended");
    await expect(liveRow.getByRole("button", { name: /^End chat: / })).toHaveCount(0);
    await expect(page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name: "Chat for Live hosted chat" })).toHaveAttribute("title", /\(ended\)$/);
  });

  async function arrowTo(page: Page, row: ReturnType<Page["locator"]>) {
    for (let step = 0; step < 6; step += 1) {
      if (await row.getAttribute("aria-selected") === "true") return;
      await page.keyboard.press("ArrowDown");
    }
    await expect(row).toHaveAttribute("aria-selected", "true");
  }

  test("previews a marked chat on a keyboard move and acknowledges it only when opened", { tag: "@case-agent-chat-preview" }, async ({ page }) => {
    const hosted = await serveHostedChats(page, context.module.id);
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const tabs = page.getByRole("tablist", { name: "Workspace tabs" });
    const liveRow = page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`);
    const endedRow = page.locator(`[data-task-id="__instant_run__:${ENDED_CHAT}"]`);
    const mark = endedRow.getByRole("img", { name: "Active outside Ticketry" });

    await liveRow.click();
    await expect(liveRow).toHaveAttribute("aria-selected", "true");
    await arrowTo(page, endedRow);
    const endedChat = tabs.getByRole("tab", { name: "Chat for Ended hosted chat" });
    await expect(endedChat).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("status").filter({ hasText: "Hosted chats open in the desktop app." })).toBeVisible();
    // Passing over the row neither acknowledges nor clears the mark.
    await page.waitForTimeout(500);
    expect(hosted.acknowledged).toEqual([]);
    await expect(mark).toBeVisible();

    // Diving into it (Enter) opens it, which acknowledges once; a click after
    // changes nothing. Right selects the tab afresh, which clears the preview
    // too (unit test in chatTargetRestoration.test.tsx).
    await page.keyboard.press("Enter");
    await expect.poll(() => hosted.acknowledged).toEqual([ENDED_CHAT]);
    await expect(mark).toHaveCount(0);
    await endedRow.click();
    await expect(endedChat).toHaveAttribute("aria-selected", "true");
    expect(hosted.acknowledged).toEqual([ENDED_CHAT]);
  });

  test("acknowledges a marked chat that a reload reopens", { tag: "@case-agent-chat-restore" }, async ({ page }) => {
    const hosted = await serveHostedChats(page, context.module.id);
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const tabs = page.getByRole("tablist", { name: "Workspace tabs" });
    const liveRow = page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`);
    const endedRow = page.locator(`[data-task-id="__instant_run__:${ENDED_CHAT}"]`);

    await liveRow.click();
    await arrowTo(page, endedRow);
    await expect(tabs.getByRole("tab", { name: "Chat for Ended hosted chat" })).toHaveAttribute("aria-selected", "true");
    expect(hosted.acknowledged).toEqual([]);

    // The previewed chat is the saved target; a reload opens it, which acknowledges it.
    await page.reload();
    await expect(endedRow).toHaveAttribute("aria-selected", "true");
    await expect(tabs.getByRole("tab", { name: "Chat for Ended hosted chat" })).toHaveAttribute("aria-selected", "true");
    await expect.poll(() => hosted.acknowledged).toEqual([ENDED_CHAT]);
    await expect(endedRow.getByRole("img", { name: "Active outside Ticketry" })).toHaveCount(0);
  });

  test("lands on Details when a saved chat is no longer listed", { tag: "@case-agent-chat-restore-missing" }, async ({ page }) => {
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const terminalRow = page.locator(`[data-task-id="__instant_run__:${runId}"]`);
    await terminalRow.click();
    await expect(terminalRow).toHaveAttribute("aria-selected", "true");
    const bucket = `__scratch__:${context.module.id}`;
    await page.evaluate((key) => {
      const stored = JSON.parse(localStorage.getItem("studio.activeWorkspaceByBucket:v2") ?? "{}");
      stored[key] = { kind: "chat", agentRunId: "chat-e2e-gone" };
      localStorage.setItem("studio.activeWorkspaceByBucket:v2", JSON.stringify(stored));
    }, bucket);

    await page.reload();
    // Conversations' Details is the New conversation row, with no chat open.
    await expect(page.getByRole("treeitem", { name: /^New conversation/ })).toHaveAttribute("aria-selected", "true");
    await expect(terminalRow).toHaveAttribute("aria-selected", "false");
    await expect(page.getByRole("tab", { name: /^Chat for / })).toHaveCount(0);
    await expect.poll(() => page.evaluate((key) =>
      JSON.parse(localStorage.getItem("studio.activeWorkspaceByBucket:v2") ?? "{}")[key], bucket))
      .toEqual({ kind: "details" });
  });

  test("hides a development chat tab and closes a hosted chat with the host off", { tag: "@case-agent-chat-close" }, async ({ page }) => {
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

    // A hosted chat can close with the host off. The browser checks the
    // Ticketry close; chat-host tests check the queued work on reconnect.
    const hosted = await serveHostedChats(page, context.module.id);
    await page.unroute("**/agent-chat-dev");
    await mockChatHost(page, "off");
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const liveRow = page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`);
    const endedRow = page.locator(`[data-task-id="__instant_run__:${ENDED_CHAT}"]`);
    await liveRow.click();
    const liveChat = tabs.getByRole("tab", { name: "Chat for Live hosted chat" });
    await expect(liveChat).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "browser-hosted");
    await page.getByRole("button", { name: "Close chat for Live hosted chat" }).click();
    // The selection moved off when the close was sent; the row stays to reselect.
    await expect(page.getByText(/^Chat could not be closed: /)).toBeVisible();
    await expect(liveRow).toBeVisible();
    await expect(liveRow.getByRole("alert")).toHaveCount(0);
    await liveRow.click();
    await expect(liveChat).toHaveAttribute("aria-selected", "true");
    await page.getByRole("button", { name: "Close chat for Live hosted chat" }).click();
    await expect(liveRow).toHaveCount(0);
    await expect(liveChat).toHaveCount(0);
    const newConversation = page.getByRole("treeitem", { name: /^New conversation/ });
    await expect(newConversation).toHaveAttribute("aria-selected", "true");
    // The workspace hides, so the keyboard lands on the Conversations tree.
    const conversationsTree = page.locator('[data-pane="tasks"] [role="tree"]');
    await expect(conversationsTree).toBeFocused();
    const bucket = `__scratch__:${context.module.id}`;
    const rememberedTarget = () => page.evaluate((key) =>
      JSON.parse(localStorage.getItem("studio.activeWorkspaceByBucket:v2") ?? "{}")[key], bucket);
    await expect.poll(rememberedTarget).toEqual({ kind: "details" });

    // Command-W closes the selected ended chat the same way. While the close
    // is in flight its row reads Closing…, is busy and takes no click, and
    // the selection, the saved target and the keyboard have already moved.
    await endedRow.click();
    await expect(tabs.getByRole("tab", { name: "Chat for Ended hosted chat" })).toHaveAttribute("aria-selected", "true");
    await expect.poll(rememberedTarget).toEqual({ kind: "chat", agentRunId: ENDED_CHAT });
    const releaseClose = hosted.holdNextClose();
    await page.keyboard.press("Meta+w");
    await expect(endedRow).toHaveAttribute("aria-busy", "true");
    await expect(endedRow).toContainText("Closing…");
    await expect(newConversation).toHaveAttribute("aria-selected", "true");
    await expect.poll(rememberedTarget).toEqual({ kind: "details" });
    await expect(conversationsTree).toBeFocused();
    // Forced: the busy row is aria-disabled, and the click must do nothing.
    await endedRow.click({ force: true });
    await expect(newConversation).toHaveAttribute("aria-selected", "true");
    releaseClose();
    await expect(endedRow).toHaveCount(0);
    await expect(newConversation).toHaveAttribute("aria-selected", "true");
    expect(hosted.closes).toEqual([LIVE_CHAT, LIVE_CHAT, ENDED_CHAT]);

    // A reload lists neither closed chat.
    await page.reload();
    await expect(page.locator(`[data-task-id="__instant_run__:${LIVE_CHAT}"]`)).toHaveCount(0);
    await expect(page.locator(`[data-task-id="__instant_run__:${ENDED_CHAT}"]`)).toHaveCount(0);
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

  test("opens a hosted chat that needs the desktop app and starts a refused Chat launch in a terminal", { tag: "@case-agent-chat-hosted-run" }, async ({ page }) => {
    const launched = await chatHostCases.agentChatHostedRun(page, { moduleId: context.module.id, open: () => openModuleTab(page) });
    await releaseConversation(launched);
  });

  test("keeps the browser chat host Off, never checking or unreachable", { tag: "@case-agent-chat-host-unreachable" }, async ({ page }) => {
    await chatHostCases.agentChatHostUnreachable(page, { moduleId: context.module.id, open: () => openModuleTab(page) });
  });

  test("shows no chat host install state in the browser and keeps the desktop-app note", { tag: "@case-agent-chat-host-install" }, async ({ page }) => {
    await chatHostInstallCases.agentChatHostInstall(page, { moduleId: context.module.id, open: () => openModuleTab(page) });
  });

  test("keeps the terminal when the chat endpoint fails", { tag: "@case-agent-chat-endpoint-error" }, async ({ page }) => {
    await serveChatEndpoint(page, { status: 500 });
    const tabs = await openConversation(page, "?agent-chat=1");
    await expect(tabs.getByRole("tab")).toHaveCount(1);
    await expect(tabs.getByRole("tab")).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
  });

  test("keeps only the Workspace rows of T3's details card and its toggle, lets Cmd+Shift+B through, and hides both when narrow", { tag: "@case-agent-chat-details-card" }, async ({ page }) => {
    // The desktop chat view's init script on a T3-shaped thread page (the desktop
    // WKWebView itself is checked by hand; see the feature map).
    await page.setViewportSize({ width: 1400, height: 900 });
    await openT3ThreadFixture(page, "wide");
    const card = page.locator("[data-thread-details-card]");
    const block = (id: string) => page.locator(`[data-thread-details-block-id="${id}"]`);
    for (const id of ["environment", "openIn", "scripts"]) await expect(block(id)).toBeVisible();
    for (const id of ["branch", "git", "repositories", "relationships"]) await expect(block(id)).toBeHidden();
    await expect(card.locator('section[aria-label="Version Control"]')).toBeHidden();
    await expect(card.locator('section[aria-label="Lineage"]')).toBeHidden();
    await expect(card).toHaveCSS("background-color", "rgb(17, 19, 23)");
    await expect(card).toHaveCSS("border-top-color", "rgb(42, 47, 58)");
    await expect(card).toHaveCSS("border-top-left-radius", "0px");

    // The header is collapsed; of its controls only the details toggle shows.
    const toggle = page.getByRole("button", { name: "Toggle thread details panel" });
    await expect(toggle).toBeVisible();
    for (const name of ["Maximize panel", "Toggle terminal drawer", "Toggle right panel", "New thread in repo"])
      await expect(page.getByRole("button", { name })).toBeHidden();
    await expect(page.locator("[data-chat-header]")).toHaveCSS("height", "0px");
    const toggleBox = (await toggle.boundingBox())!;
    const cardBox = (await card.boundingBox())!;
    expect(cardBox.y).toBeGreaterThanOrEqual(toggleBox.y + toggleBox.height);

    // Cmd+Shift+B reaches T3; the left sidebar's Cmd+B and other variants do not.
    await page.getByLabel("Composer").focus();
    await page.keyboard.press("Meta+Shift+B");
    await page.keyboard.press("Meta+B");
    await page.keyboard.press("Meta+Alt+Shift+B");
    expect(await chordsSeenByT3(page)).toEqual(["Shift+KeyB"]);

    // Narrow: T3 makes the card a popover; it and its trigger stay hidden, and so does the chord.
    const narrow = await page.context().newPage();
    await narrow.setViewportSize({ width: 900, height: 900 });
    await openT3ThreadFixture(narrow, "narrow");
    await expect(narrow.locator('[data-thread-details-panel="popover"]')).toBeHidden();
    await expect(narrow.getByRole("button", { name: "Toggle thread details panel" })).toBeHidden();
    await narrow.getByLabel("Composer").focus();
    await narrow.keyboard.press("Meta+Shift+B");
    expect(await chordsSeenByT3(narrow)).toEqual([]);
    await narrow.close();
  });
});
