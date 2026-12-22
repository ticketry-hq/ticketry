import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { featureSuite } from "./featureSuite";
import { graphql } from "../support";
import { LoadInstantLaunchSettingDocument, UpdateInstantLaunchDefaultHostDocument } from "../../src/features/settings/generated/instantLaunch.documents";
import { hostedRow, mockChatHost, mockInstantRunTickets } from "../chat-host-support";
import { chatHostInstallCases } from "../chat-host-install-support";
import { completedConversations, conversationRows, createConversationModule, fixtureConversation, observeConversationLaunch, releaseConversation, removeConversationModule } from "../conversation-support";

featureSuite("conversations", { isolation: "case" }, () => {
  let context: Awaited<ReturnType<typeof createConversationModule>>;
  test.beforeEach(async ({ request, page }) => {
    context = await createConversationModule(request);
    await page.goto("/");
    const tab = page.getByRole("tab", { name: context.module.name, exact: true });
    await tab.click();
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("treeitem", { name: /^New conversation/ })).toBeVisible();
  });
  test.afterEach(async () => {
    if (context) await removeConversationModule(context.folder);
  });

  test("lists an ended chat after the live rows, marked ended, outside the live count", { tag: "@case-conversation-chat-rows" }, async ({ page }) => {
    // No T3 sidecar runs here: the suite adds one ended chat-hosted row to the
    // module's real ticket list, the way the server lists the 20 latest.
    await page.route("**/graphql", async (route) => {
      const body = route.request().postDataJSON();
      if (body?.operationName !== "InstantRunTickets" || body.variables?.moduleId !== context.module.id) {
        await route.fallback();
        return;
      }
      const response = await route.fetch();
      const envelope = await response.json();
      envelope.data.tickets = [...envelope.data.tickets, {
        agent_run_id: "chat-e2e-lost", title: "Lost hosted chat", user_title: null,
        started_at: "2026-12-08T09:00:00Z", host: "t3_thread", t3_thread_id: "thread-lost",
        ended_at: new Date().toISOString(), end_kind: "lost", outside_activity_at: null,
        closed_at: null, closed_by: null,
      }];
      await route.fulfill({ response, json: envelope });
    });
    await page.reload();
    const row = page.locator('[data-task-id="__instant_run__:chat-e2e-lost"]');
    await expect(row.locator("[data-conversation-ended]")).toContainText("Lost");
    await expect(row.locator("[data-conversation-ended]")).toHaveAttribute("data-conversation-ended", "lost");
    await expect(page.getByRole("button", { name: "Collapse Conversations" })).toContainText("0");
    await expect(page.getByRole("button", { name: "1 ended today", exact: true })).toBeVisible();
  });

  test("lists an ended chat after a live one, marked ended, reopens it readable and keeps it after reload", { tag: "@case-conversations-ended-chat-row" }, async ({ page }) => {
    const live = page.locator('[data-task-id="__instant_run__:chat-e2e-row-live"]');
    const ended = page.locator('[data-task-id="__instant_run__:chat-e2e-row-ended"]');
    // No ended chats: no ended marks and no ended-today count.
    await expect(page.locator("[data-conversation-ended]")).toHaveCount(0);
    await expect(page.getByRole("button", { name: /ended today$/ })).toHaveCount(0);
    await mockChatHost(page, "off");
    const endedAt = new Date().toISOString();
    // A closed chat stays in the answer, flagged: it is not a row, but it
    // still ended today.
    await mockInstantRunTickets(page, [
      hostedRow("chat-e2e-row-live", "Live listed chat"),
      hostedRow("chat-e2e-row-ended", "Ended listed chat", { endedAt }),
      hostedRow("chat-e2e-row-closed", "Closed listed chat", { endedAt, closedAt: endedAt }),
    ], { moduleId: context.module.id });
    await page.reload();
    await expect(ended).toBeVisible();
    const order = await page.locator('[role="treeitem"][data-task-id^="__instant_run__:chat-e2e-row-"]')
      .evaluateAll((rows) => rows.map((row) => row.getAttribute("data-task-id")));
    expect(order).toEqual(["__instant_run__:chat-e2e-row-live", "__instant_run__:chat-e2e-row-ended"]);
    await expect(live.locator("[data-conversation-ended]")).toHaveCount(0);
    await expect(ended.locator("[data-conversation-ended]")).toContainText("Ended");
    await expect(page.getByRole("button", { name: "2 ended today", exact: true })).toBeVisible();

    await ended.click();
    const tab = page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab", { name: "Chat for Ended listed chat" });
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(tab).toHaveAttribute("title", /\(ended\)$/);
    await expect(ended.getByRole("button", { name: /^End chat: / })).toHaveCount(0);
    await page.reload();
    await expect(ended).toHaveAttribute("aria-selected", "true");
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(ended.locator("[data-conversation-ended]")).toContainText("Ended");
    await expect(page.getByRole("treeitem", { name: /Closed listed chat/ })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "2 ended today", exact: true })).toBeVisible();
  });

  test("reopens a closed Conversation from Resume and keeps the selection after reload", { tag: "@case-conversations-reopen-chat" }, async ({ page }) => {
    test.setTimeout(60_000);
    const at = new Date().toISOString();
    const chat = hostedRow("chat-e2e-resume", "Reopenable chat");
    const other = hostedRow("chat-e2e-settled", "Previously settled chat", {
      endedAt: chat.started_at, closedAt: chat.started_at, closedBy: "t3",
    });
    await mockChatHost(page, "off");
    const hosted = await mockInstantRunTickets(page, [other, chat], { moduleId: context.module.id });
    let unavailable = true;
    const reopened: string[] = [];
    await page.route("**/graphql", async (route) => {
      const body = route.request().postDataJSON();
      const id = body?.variables?.id;
      const operation = body?.operationName;
      if (id !== chat.agent_run_id || !["CloseChatConversation", "ReopenChatConversation"].includes(operation)) {
        await route.fallback();
        return;
      }
      if (operation === "ReopenChatConversation") {
        reopened.push(id);
        if (unavailable) {
          await route.fulfill({ json: { errors: [{
            message: "T3 Code cannot be reached. The chat stays closed. Try again when it is connected.",
            extensions: { code: "agent_run_reopen_host_unavailable" },
          }] } });
          return;
        }
        chat.closed_at = null;
        chat.closed_by = null;
      } else {
        chat.ended_at = at;
        chat.end_kind = "terminated";
        chat.closed_at = at;
        chat.closed_by = "person";
        chat.outside_activity_at = at;
      }
      await route.fulfill({ json: { data: { update_agent_run: {
        __typename: "AgentRuns", id, status: "terminated", endedAt: at, closedAt: chat.closed_at,
        closedBy: chat.closed_by, reopenedAt: operation === "ReopenChatConversation" ? at : null,
      } } } });
    });

    await page.reload();
    const row = page.locator('[data-task-id="__instant_run__:chat-e2e-resume"]');
    await row.click();
    await page.getByRole("button", { name: "Close chat for Reopenable chat" }).click();
    await expect(row).toHaveCount(0);
    const trigger = page.getByRole("button", { name: "Dormant tabs (2)" });
    await trigger.click();
    const menu = page.getByRole("menu", { name: "Dormant tabs" });
    const entries = menu.getByRole("menuitem", { name: /^Reopen chat / });
    await expect(entries.first()).toHaveAccessibleName("Reopen chat Reopenable chat");
    await expect(entries.first()).toBeFocused();
    await expect(entries.nth(1)).toContainText("Settled in T3");
    await entries.first().press("ArrowDown");
    await expect(entries.nth(1)).toBeFocused();
    await entries.nth(1).press("ArrowUp");
    await expect(entries.first()).toBeFocused();

    await entries.first().press("Enter");
    await expect(menu.getByRole("alert")).toContainText("T3 Code cannot be reached");
    await expect(entries.first()).toBeFocused();
    await expect(row).toHaveCount(0);

    unavailable = false;
    await entries.first().press("Enter");
    await expect(menu).toHaveCount(0);
    const tab = page.getByRole("tab", { name: "Chat for Reopenable chat" });
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(row).toHaveAttribute("aria-selected", "true");
    await expect(row.getByRole("img", { name: "Active outside Ticketry" })).toBeVisible();
    expect(hosted.acknowledged).toEqual([]);

    await page.reload();
    await expect(tab).toHaveAttribute("aria-selected", "true");
    await expect(row).toHaveAttribute("aria-selected", "true");
    await expect(row.getByRole("img", { name: "Active outside Ticketry" })).toBeVisible();
    await row.click();
    await expect.poll(() => hosted.acknowledged).toEqual([chat.agent_run_id]);
    expect(reopened).toEqual([chat.agent_run_id, chat.agent_run_id]);
  });

  test("marks a chat active outside Ticketry and clears it once opened, retrying a refused clear", { tag: "@case-conversations-outside-activity" }, async ({ page }) => {
    const live = page.locator('[data-task-id="__instant_run__:chat-e2e-mark-live"]');
    const ended = page.locator('[data-task-id="__instant_run__:chat-e2e-mark-ended"]');
    const markedAt = new Date().toISOString();
    await mockChatHost(page, "off");
    const hosted = await mockInstantRunTickets(page, [
      hostedRow("chat-e2e-mark-live", "Unmarked live chat"),
      hostedRow("chat-e2e-mark-ended", "Marked ended chat", { endedAt: markedAt, outsideActivityAt: markedAt }),
    ], { moduleId: context.module.id });
    hosted.refuseAcknowledgements = 1;
    await page.reload();
    const mark = ended.getByRole("img", { name: "Active outside Ticketry" });
    await expect(mark).toBeVisible();
    await expect(live.getByRole("img", { name: "Active outside Ticketry" })).toHaveCount(0);

    // A refused acknowledgement keeps the mark; the next showing tries again.
    await ended.click();
    await expect.poll(() => hosted.acknowledged).toEqual(["chat-e2e-mark-ended"]);
    await expect(mark).toBeVisible();
    await live.click();
    await expect(live).toHaveAttribute("aria-selected", "true");
    await ended.click();
    await expect.poll(() => hosted.acknowledged).toEqual(["chat-e2e-mark-ended", "chat-e2e-mark-ended"]);
    await expect(mark).toHaveCount(0);
    await page.reload();
    await expect(ended.locator("[data-conversation-ended]")).toContainText("Ended");
    await expect(mark).toHaveCount(0);
  });

  test("[web-scratch-01] starts a new conversation through the default launch policy", { tag: "@case-web-scratch-01" }, async ({ page, request }) => {
    test.setTimeout(60_000);
    const { runId, variables: launchVariables } = await observeConversationLaunch(page, () => page.getByRole("treeitem", { name: /^New conversation/ }).click());
    expect(launchVariables).toMatchObject({ kind: "instant" });
    expect(launchVariables).not.toHaveProperty("provider");
    expect(launchVariables).not.toHaveProperty("model");
    expect(launchVariables).not.toHaveProperty("reasoning");
    expect(launchVariables).not.toHaveProperty("prompt");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId })]));
    await expect.poll(() => fixtureConversation(runId)).toMatchObject({ runId });
    await expect(page.getByTestId("terminal-host-wrapper")).toBeVisible();
    await page.reload();
    await expect(page.locator("[data-conversation-rename]")).toBeVisible();
    await releaseConversation(runId);
    await expect.poll(() => completedConversations(request, context.project.id, context.module.id), { timeout: 25_000 }).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId, ended_at: expect.any(String) })]));
    await page.reload();
    await expect(page.getByRole("button", { name: "1 ended today", exact: true })).toBeVisible();
  });

  test("starts a default conversation through the instant keyboard action", { tag: "@case-conversation-instant-keyboard" }, async ({ page, request }) => {
    await page.getByRole("button", { name: "Collapse Conversations", exact: true }).focus();
    const keyboard = await observeConversationLaunch(page, () => page.keyboard.press("Meta+i"));
    expect(keyboard.variables).toMatchObject({ kind: "instant" });
    expect(keyboard.variables).not.toHaveProperty("provider");
    expect(keyboard.variables).not.toHaveProperty("prompt");
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: keyboard.runId })]));
    await releaseConversation(keyboard.runId);
  });

  test("keeps a cancelled composer draft and rejects an empty first message", { tag: "@case-conversation-composer-cancel" }, async ({ page, request }) => {
    expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    const input = page.getByRole("textbox", { name: "First message for the new conversation" });
    await expect(input).toBeFocused();
    await expect(page.getByRole("button", { name: "Start", exact: true })).toBeDisabled();
    await input.fill("   ");
    await expect(page.getByRole("button", { name: "Start", exact: true })).toBeDisabled();
    await input.fill("Retained draft");
    await input.press("Enter");
    await expect(input).toHaveValue("Retained draft\n");
    await input.press("Escape");
    await expect(input).toHaveCount(0);
    await page.keyboard.press("Meta+Shift+i");
    await expect(input).toHaveValue("Retained draft\n");
    expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
    await input.press("Escape");
  });

  test("submits a trimmed composer message with an explicit activated provider", { tag: "@case-conversation-composer-launch" }, async ({ page, request }) => {
    await page.keyboard.press("Meta+Shift+i");
    const input = page.getByRole("textbox", { name: "First message for the new conversation" });
    await input.fill("  Fixture conversation prompt  ");
    await page.getByRole("combobox", { name: "Agent for the new conversation" }).selectOption("codex");
    const { runId, variables } = await observeConversationLaunch(page, () => input.press("Control+Enter"));
    expect(variables).toMatchObject({ kind: "instant", prompt: "Fixture conversation prompt", provider: "codex" });
    await expect(input).toHaveCount(0);
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId })]));
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await expect(input).toHaveValue("");
    await input.press("Escape");
    await releaseConversation(runId);
  });

  test("refuses a chat when the chat host is not running and starts a terminal instead", { tag: "@case-conversation-composer-chat-refused" }, async ({ page, request }) => {
    // The browser never runs a chat host, so it reports Off: Chat stays
    // choosable, says why it cannot start, and offers a terminal.
    const chatCreates: string[] = [];
    page.on("request", (sent) => {
      if (sent.url().endsWith("/graphql") && sent.postDataJSON()?.operationName === "CreateAgentRun") chatCreates.push(sent.url());
    });
    await page.keyboard.press("Meta+Shift+i");
    const input = page.getByRole("textbox", { name: "First message for the new conversation" });
    const hosts = page.getByRole("radiogroup", { name: "Where the conversation runs" });
    await expect(hosts.getByRole("radio", { name: "Default (Terminal)" })).toHaveAttribute("aria-checked", "true");
    // Arrow keys move the choice like native radios; the Conversations tree
    // behind the composer must not take them.
    const selectedRows = () => page.locator('[role="treeitem"][aria-selected="true"]').evaluateAll((rows) => rows.map((row) => row.getAttribute("data-task-id")));
    const selectedBefore = await selectedRows();
    await hosts.getByRole("radio", { name: "Default (Terminal)" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(hosts.getByRole("radio", { name: "Terminal", exact: true })).toHaveAttribute("aria-checked", "true");
    await page.keyboard.press("ArrowRight");
    await expect(hosts.getByRole("radio", { name: "Chat", exact: true })).toHaveAttribute("aria-checked", "true");
    await expect(hosts.getByRole("radio", { name: "Chat", exact: true })).toBeFocused();
    expect(await selectedRows()).toEqual(selectedBefore);
    await expect(page.getByText("Chat host is not running", { exact: true })).toBeVisible();
    await input.fill("Chat refusal prompt");
    await page.getByRole("button", { name: "Start", exact: true }).click();
    const refusal = page.getByRole("alert").filter({ hasText: "Chat host is not running" });
    await expect(refusal).toBeFocused();
    await expect(input).toHaveValue("Chat refusal prompt");
    expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
    const { runId, variables } = await observeConversationLaunch(page, () => refusal.getByRole("button", { name: "Start in a terminal instead" }).click());
    expect(variables).toMatchObject({ kind: "instant", prompt: "Chat refusal prompt" });
    await expect(input).toHaveCount(0);
    expect(chatCreates).toEqual([]);
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId })]));
    await releaseConversation(runId);
  });

  test("opens the composer on Chat when the default host is Chat and no prompt was given", { tag: "@case-conversation-chat-default" }, async ({ page, request }) => {
    const saved = (await graphql(request, LoadInstantLaunchSettingDocument, {})).instant_launch_setting?.value as { initial_prompt?: string; auto_close?: boolean } | null;
    const restore = { initialPrompt: saved?.initial_prompt ?? "", autoClose: saved?.auto_close ?? false };
    await graphql(request, UpdateInstantLaunchDefaultHostDocument, { ...restore, defaultHost: "t3_thread" });
    try {
      await page.reload();
      await page.getByRole("tab", { name: context.module.name, exact: true }).click();
      await page.getByRole("treeitem", { name: /^New conversation/ }).click();
      const hosts = page.getByRole("radiogroup", { name: "Where the conversation runs" });
      await expect(hosts.getByRole("radio", { name: "Chat", exact: true })).toHaveAttribute("aria-checked", "true");
      await expect(hosts.getByRole("radio", { name: "Default (Chat)" })).toBeVisible();
      await expect(page.getByRole("textbox", { name: "First message for the new conversation" })).toBeFocused();
      expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
      await page.keyboard.press("Escape");
    } finally {
      await graphql(request, UpdateInstantLaunchDefaultHostDocument, { ...restore, defaultHost: "terminal" });
    }
  });

  test("keeps the composer's Chat note to the host and offers no chat host download in the browser", { tag: "@case-conversation-composer-install-absent" }, async ({ page }) => {
    await chatHostInstallCases.conversationComposerInstallAbsent(page, {
      moduleId: context.module.id,
      open: async () => {
        await page.goto("/");
        await page.getByRole("tab", { name: context.module.name, exact: true }).click();
      },
    });
  });

  test("recovers a failed conversation launch without inventing a successful run", { tag: "@case-conversation-launch-recovery" }, async ({ page, request }) => {
    let refused = false;
    await page.route("**/graphql", async route => {
      if (!refused && route.request().postDataJSON()?.operationName === "CreateTerminalSession") {
        refused = true;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture launch boundary unavailable" }] }) });
      } else await route.continue();
    });
    await page.getByRole("treeitem", { name: /^New conversation/ }).click();
    await expect(page.getByText("Conversation did not start", { exact: true })).toBeVisible();
    expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
    await page.getByRole("dialog", { name: "Conversation did not start" }).getByRole("button", { name: "Close", exact: true }).click();
    await page.unroute("**/graphql");
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    const input = page.getByRole("textbox", { name: "First message for the new conversation" });
    await input.fill("Retry composer launch");
    refused = false;
    await page.route("**/graphql", async route => {
      if (!refused && route.request().postDataJSON()?.operationName === "CreateTerminalSession") {
        refused = true;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture composer boundary unavailable" }] }) });
      } else await route.continue();
    });
    await page.getByRole("button", { name: "Start", exact: true }).click();
    await expect(page.getByRole("dialog", { name: "Conversation did not start" })).toBeVisible();
    expect(await conversationRows(request, context.project.id, context.module.id)).toEqual([]);
    await page.getByRole("dialog", { name: "Conversation did not start" }).getByRole("button", { name: "Close", exact: true }).click();
    await page.unroute("**/graphql");
    await page.getByRole("button", { name: "Start a conversation with a prompt", exact: true }).click();
    await input.fill("Recovered composer launch");
    const { runId } = await observeConversationLaunch(page, () => page.getByRole("button", { name: "Start", exact: true }).click());
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId })]));
    await releaseConversation(runId);
  });

  test("renames a concrete conversation with cancel, blank validation and failed-write retry", { tag: "@case-conversation-rename-recovery" }, async ({ page, request }) => {
    const { runId } = await observeConversationLaunch(page, () => page.getByRole("treeitem", { name: /^New conversation/ }).click());
    await expect.poll(() => fixtureConversation(runId)).toMatchObject({ runId });
    const rename = page.locator("[data-conversation-rename]");
    await expect(rename).toBeVisible();
    await expect(rename).toHaveText("Fixture conversation title");
    const original = await rename.innerText();
    await rename.click();
    const input = page.getByRole("textbox", { name: "Conversation title", exact: true });
    await input.fill("Cancelled rename");
    await input.press("Escape");
    await expect(rename).toHaveText(original);
    await rename.click();
    await input.fill("  ");
    await input.press("Enter");
    await expect(page.getByRole("alert")).toHaveText("A conversation title is required.");
    let refused = false;
    await page.route("**/graphql", async route => {
      if (!refused && route.request().postDataJSON()?.operationName === "UpdateInstantConversationTitle") {
        refused = true;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture rename boundary unavailable" }] }) });
      } else await route.continue();
    });
    await input.fill("  Saved conversation  ");
    await input.press("Enter");
    await expect(page.getByRole("alert")).toContainText("Fixture rename boundary unavailable");
    await expect(input).toHaveValue("  Saved conversation  ");
    await page.unroute("**/graphql");
    await input.press("Enter");
    await expect(rename).toHaveText("Saved conversation");
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: runId, user_title: "Saved conversation", title: "Saved conversation" })]));
    await page.reload();
    await expect(page.getByRole("treeitem", { name: /Saved conversation/ })).toBeVisible();
    await releaseConversation(runId);
  });
  test("refreshes provider titles and selects the terminal belonging to each conversation", { tag: "@case-conversation-title-terminal" }, async ({ page, request }) => {
    await writeFile(join(process.env.TICKETRY_E2E_PROVIDER_DIR!, "title-control.json"), JSON.stringify({ title: null }));
    let titleRefused = false;
    await page.route("**/graphql", async route => {
      if (route.request().postDataJSON()?.operationName === "InstantRunTicketTitle") {
        titleRefused = true;
        await route.fulfill({ contentType: "application/json", body: JSON.stringify({ errors: [{ message: "Fixture title read unavailable" }] }) });
      } else await route.continue();
    });
    const first = await observeConversationLaunch(page, () => page.getByRole("treeitem", { name: /^New conversation/ }).click());
    await expect.poll(() => fixtureConversation(first.runId)).toMatchObject({ runId: first.runId });
    await expect.poll(() => titleRefused).toBe(true);
    const firstRow = page.locator(`[data-task-id="__instant_run__:${first.runId}"]`);
    await expect(firstRow).toContainText("Untitled instant chat");
    await page.unroute("**/graphql");
    await page.reload();
    await firstRow.click();
    await expect(firstRow).toContainText("Untitled instant chat");
    const viewers = page.getByTestId("retained-terminal-viewer");
    const presentedViewer = viewers.filter({ visible: true });
    const expectPresentedRun = async (runId: string) => {
      await expect(presentedViewer).toHaveCount(1);
      await expect(presentedViewer).toHaveAttribute("data-terminal-run-id", runId);
      const tabs = page.getByRole("tablist", { name: "Workspace tabs" }).getByRole("tab");
      await expect(tabs).toHaveCount(1);
      await expect(tabs).toHaveAttribute("aria-selected", "true");
    };
    await expectPresentedRun(first.runId);
    const firstViewer = await presentedViewer.elementHandle();
    expect(firstViewer).toBeTruthy();
    await writeFile(join(process.env.TICKETRY_E2E_PROVIDER_DIR!, "title-control.json"), JSON.stringify({ title: "Fixture conversation title" }));
    const second = await observeConversationLaunch(page, () => page.getByRole("treeitem", { name: /^New conversation/ }).click());
    await expect.poll(() => fixtureConversation(second.runId)).toMatchObject({ runId: second.runId });
    await expectPresentedRun(second.runId);
    const secondViewer = await presentedViewer.elementHandle();
    expect(secondViewer).toBeTruthy();
    await firstRow.click();
    await expect(firstRow).toHaveAttribute("aria-selected", "true");
    await expect(firstRow).toContainText("Fixture conversation title");
    await expectPresentedRun(first.runId);
    await expect(page.locator(`[data-terminal-run-id="${second.runId}"]`)).toBeHidden();
    await page.locator("[data-conversation-rename]").click();
    await page.getByRole("textbox", { name: "Conversation title", exact: true }).fill("Manual title wins");
    await page.getByRole("textbox", { name: "Conversation title", exact: true }).press("Enter");
    await expect(firstRow).toContainText("Manual title wins");
    await page.locator(`[data-task-id="__instant_run__:${second.runId}"]`).click();
    await expectPresentedRun(second.runId);
    await firstRow.click();
    await expectPresentedRun(first.runId);
    for (const [viewer, runId] of [[firstViewer!, first.runId], [secondViewer!, second.runId]] as const) {
      expect(await viewer.evaluate((node, id) => node === document.querySelector(`[data-testid="retained-terminal-viewer"][data-terminal-run-id="${id}"]`), runId)).toBe(true);
    }
    await expect(firstRow).toContainText("Manual title wins");
    await page.reload();
    await expect(firstRow).toContainText("Manual title wins");
    await firstRow.click();
    await expectPresentedRun(first.runId);
    await expect.poll(() => conversationRows(request, context.project.id, context.module.id)).toEqual(expect.arrayContaining([expect.objectContaining({ agent_run_id: first.runId, user_title: "Manual title wins" })]));
    await releaseConversation(first.runId);
    await releaseConversation(second.runId);
  });

});
