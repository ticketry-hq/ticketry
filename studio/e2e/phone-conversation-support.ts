import { expect, type APIRequestContext, type Locator, type Page, type Request } from "@playwright/test";
import { hostedRow } from "./chat-host-support";
import {
  conversationRows,
  observeConversationLaunch,
  releaseConversation,
  type createConversationModule,
} from "./conversation-support";

/**
 * Conversations on the phone. No chat host runs in the browser stack, so the
 * cases over the real phone link add chat rows to the Mac's real list answer,
 * and only ended ones: a live one also needs a run in the status stream. Live
 * chats, and what is done to them, use the page's invented data.
 */

/** What the suite hands to a case over the phone link. */
export interface PhoneConversationContext {
  /** Pairs with the stack's phone link and waits for home. */
  pair(page: Page): Promise<void>;
  openModule(page: Page, name: string): Promise<void>;
  /** A module with a folder. */
  context: Awaited<ReturnType<typeof createConversationModule>>;
  /** A module without a folder or a conversation. */
  folderless: { id: string; name: string };
}

type AddedRow = ReturnType<typeof hostedRow> & { module_id: string; agent: string };

/** Adds chats to every answer of the phone's list. The rest of the link stays real. */
async function addChatRows(page: Page, rows: readonly AddedRow[]): Promise<void> {
  await page.route("**/phone-link/graphql", async (route) => {
    if (route.request().postDataJSON()?.operationName !== "PhoneConversations") return route.fallback();
    const response = await route.fetch();
    const envelope = await response.json();
    envelope.data.conversations.push(
      ...rows.map((row) => ({ ...row, __typename: "InstantRunTicket" })),
    );
    await route.fulfill({ response, json: envelope });
  });
}

const minutesAgo = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();
const section = (page: Page) => page.getByRole("region", { name: "Conversations" });
const fold = (page: Page) => section(page).getByRole("button", { name: /^Conversations/ });
/** A conversation's row: its button, and how it stands beside it. */
const row = (within: Page | Locator, title: string) => within.locator(".item").filter({ hasText: title });
/** The names on the list, in order. */
const names = (page: Page) => section(page).locator(".item b");
const sheet = (page: Page) => page.getByRole("dialog", { name: "New conversation" });
const message = (page: Page) => sheet(page).getByRole("textbox", { name: "First message" });
const start = (page: Page) => sheet(page).getByRole("button", { name: "Start", exact: true });
const newHere = (page: Page) => section(page).getByRole("button", { name: "New conversation" });

async function moreAction(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: "More actions" }).click();
  await page.getByRole("dialog").getByRole("button", { name }).click();
}

const chats = ({ context, folderless }: PhoneConversationContext): AddedRow[] => {
  const here = { module_id: context.module.id, agent: "claude" };
  return [
    { ...hostedRow("phone-ended", "Phone ended chat", { endedAt: minutesAgo(5) }), ...here },
    { ...hostedRow("phone-lost", "Phone lost chat", { endedAt: minutesAgo(9), endKind: "lost" }),
      module_id: folderless.id, agent: "codex" },
    { ...hostedRow("phone-closed", "Phone closed chat", { endedAt: minutesAgo(2), closedAt: minutesAgo(1) }), ...here },
  ];
};

const demo = (page: Page, scenario: string) => page.goto(`/phone.html?demo=${scenario}`);

/** Over the phone link and the Mac's real answers. */
export const phoneConversationLinkCases = {
  async conversations(page: Page, phone: PhoneConversationContext, request: APIRequestContext): Promise<void> {
    const { pair, openModule, context, folderless } = phone;
    const phoneSize = page.viewportSize()!;
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/");
    await page.getByRole("tab", { name: context.module.name, exact: true }).click();
    const { runId } = await observeConversationLaunch(page, () =>
      page.getByRole("treeitem", { name: /^New conversation/ }).click());
    const onTheMac = async () => (await conversationRows(request, context.project.id, context.module.id))
      .map((one) => one.agent_run_id);
    await expect.poll(onTheMac).toEqual([runId]);

    await page.setViewportSize(phoneSize);
    await addChatRows(page, chats(phone));
    await pair(page);
    expect(await onTheMac()).toEqual([runId]);
    await expect(page.getByRole("region", { name: "Now" })).toContainText("Nothing running");
    await expect(row(section(page), "Phone ended chat")).toContainText(context.module.name);
    await expect(row(section(page), "Phone ended chat")).toContainText("Ended");
    await expect(row(section(page), "Phone lost chat")).toContainText(folderless.name);
    await expect(row(section(page), "Phone lost chat")).toContainText("Lost");
    await expect(names(page)).toHaveText(["Phone ended chat", "Phone lost chat"]);
    await expect(fold(page)).toContainText("0 live");

    await openModule(page, context.module.name);
    await expect(names(page)).toHaveText(["Phone ended chat"]);
    await fold(page).click();
    await expect(section(page).locator(".item")).toHaveCount(0);
    await page.reload();
    await expect(fold(page)).toHaveAttribute("aria-expanded", "false");
    await page.getByRole("navigation", { name: "Modules" }).getByRole("button", { name: /^All/ }).click();
    await expect(fold(page)).toHaveAttribute("aria-expanded", "false");
    await fold(page).click();
    await expect(names(page)).toHaveText(["Phone ended chat", "Phone lost chat"]);
    await releaseConversation(runId);
  },

  async conversationRefused(page: Page, phone: PhoneConversationContext, request: APIRequestContext): Promise<void> {
    const { pair, openModule, context } = phone;
    const asked: { clientRequestId: string; prompt: string; moduleId: string }[] = [];
    page.on("request", (sent: Request) => {
      if (!sent.url().endsWith("/phone-link/graphql")) return;
      const body = sent.postDataJSON();
      if (body?.operationName === "CreateAgentRun") asked.push(body.variables.input);
    });
    await pair(page);
    await openModule(page, context.module.name);
    await newHere(page).click();
    await expect(sheet(page).getByRole("button", { name: context.module.name })).toHaveAttribute("aria-pressed", "true");
    await expect(start(page)).toBeDisabled();
    await message(page).fill("   ");
    await expect(start(page)).toBeDisabled();
    await message(page).fill("Phone first message");
    await page.keyboard.press("Escape");
    await expect(page.getByText("Draft kept")).toBeVisible();
    await page.reload();
    await newHere(page).click();
    await expect(message(page)).toHaveValue("Phone first message");

    const refusal = sheet(page).getByText("Chat is not running on your Mac. Open Ticketry there and turn it on.");
    await start(page).click();
    await expect(refusal).toBeVisible();
    await expect(message(page)).toHaveValue("Phone first message");
    // The same words after a reload are the same request; other words are not.
    await page.reload();
    await newHere(page).click();
    await start(page).click();
    await expect(refusal).toBeVisible();
    await message(page).fill("Phone other message");
    await sheet(page).getByRole("button", { name: "Try again" }).click();
    await expect.poll(() => asked.length).toBe(3);
    await expect(refusal).toBeVisible();
    expect(asked.map(({ prompt }) => prompt)).toEqual(["Phone first message", "Phone first message", "Phone other message"]);
    expect(asked[1]).toEqual(asked[0]);
    expect(asked[2].clientRequestId).not.toBe(asked[0].clientRequestId);
    const chatsOnTheMac = (await conversationRows(request, context.project.id, context.module.id))
      .filter(({ host }) => host === "t3_thread");
    expect(chatsOnTheMac).toEqual([]);
  },

  /** The Mac's answer to a repeat is made up: no chat host runs here to refuse a launch. */
  async conversationSettled(page: Page, phone: PhoneConversationContext): Promise<void> {
    const { pair, openModule, context } = phone;
    const asked: { clientRequestId: string; prompt: string }[] = [];
    const at = minutesAgo(1);
    const settled = [
      null, // Lost on its way.
      { status: "failed", endedAt: at, closedAt: null },
      { status: "terminated", endedAt: at, closedAt: at },
    ];
    await page.route("**/phone-link/graphql", async (route) => {
      const body = route.request().postDataJSON();
      if (body?.operationName !== "CreateAgentRun") return route.fallback();
      const answer = settled[asked.push(body.variables.input) - 1];
      if (!answer) return route.abort();
      await route.fulfill({ json: { data: { agent_run_create: {
        __typename: "AgentRuns", id: `phone-settled-${asked.length}`, agent: "claude", host: "t3_thread", ...answer,
      } } } });
    });
    await pair(page);
    await openModule(page, context.module.name);
    await newHere(page).click();
    await message(page).fill("Phone settled message");
    await start(page).click();
    await expect(sheet(page).getByText(/^Your Mac did not answer\./)).toBeVisible();
    await page.reload();
    await newHere(page).click();
    await start(page).click();
    await expect(sheet(page).getByText("The agent did not start on your Mac. Try again.")).toBeVisible();
    await expect(message(page)).toHaveValue("Phone settled message");
    await sheet(page).getByRole("button", { name: "Try again" }).click();
    await expect(sheet(page).getByText("This conversation was started, then closed. Try again to start a new one.")).toBeVisible();
    await expect(message(page)).toHaveValue("Phone settled message");
    await sheet(page).getByRole("button", { name: "Try again" }).click();
    await expect.poll(() => asked.length).toBe(4);
    const [lost, failed, closed, last] = asked.map(({ clientRequestId }) => clientRequestId);
    expect(failed).toBe(lost);
    expect(new Set([failed, closed, last]).size).toBe(3);
    await page.keyboard.press("Escape");
    await expect(section(page).getByText("No conversations here yet.")).toBeVisible();
  },

  async conversationNoFolder(page: Page, phone: PhoneConversationContext): Promise<void> {
    const { pair, openModule, context, folderless } = phone;
    await pair(page);
    const { name } = folderless;
    await openModule(page, name);
    await expect(section(page).getByText("No conversations here yet.")).toBeVisible();
    await newHere(page).click();
    await message(page).fill("Phone message without a folder");
    await expect(sheet(page).getByText(`${name} has no folder on your Mac. Link one in Ticketry on the Mac.`)).toBeVisible();
    await expect(start(page)).toBeDisabled();
    await sheet(page).getByRole("button", { name: context.module.name }).click();
    await expect(start(page)).toBeEnabled();
  },

  async conversationCloseRefused(page: Page, phone: PhoneConversationContext): Promise<void> {
    const { pair } = phone;
    // The added chat exists only in the list, so the real Mac cannot close it.
    await addChatRows(page, chats(phone));
    await pair(page);
    await row(section(page), "Phone ended chat").click();
    await moreAction(page, "Close chat…");
    const question = page.getByRole("dialog", { name: "Close “Phone ended chat”?" });
    await question.getByRole("button", { name: "Close chat" }).click();
    await expect(question.locator(".problem")).toBeVisible();
    await question.getByRole("button", { name: "Keep it" }).click();
    await page.getByRole("button", { name: "Back" }).click();
    await expect(row(section(page), "Phone ended chat")).toBeVisible();
  },

  async conversationEndedUnread(page: Page, phone: PhoneConversationContext): Promise<void> {
    const { pair, context } = phone;
    await addChatRows(page, chats(phone));
    await pair(page);
    await row(section(page), "Phone ended chat").click();
    // The Mac's own refusal: no chat host runs here that could read it.
    const problem = page.getByRole("alert").filter({ hasText: "The chat did not load." });
    const ended = page.getByText("This agent has ended. Files it changed are still on your Mac.");
    await expect(problem).toBeVisible();
    await expect(ended).toBeVisible();
    await page.route("**/phone-link/runs/phone-ended/conversation*", (route) => route.fulfill({ json: {
      sequence: 1, working: false, truncated: false, request: null,
      entries: [{ id: "phone-first", kind: "person", text: "Phone first words", detail: null, status: "done", at: minutesAgo(8) }],
    } }));
    await problem.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByText("Phone first words")).toBeVisible();
    await expect(problem).toHaveCount(0);
    await expect(ended).toBeVisible();
    await page.getByRole("button", { name: "New conversation…" }).click();
    await expect(sheet(page).getByRole("button", { name: context.module.name })).toHaveAttribute("aria-pressed", "true");
  },

  async conversationsOffline(page: Page, phone: PhoneConversationContext): Promise<void> {
    const { pair, openModule, context } = phone;
    await addChatRows(page, chats(phone));
    await pair(page);
    await openModule(page, context.module.name);
    await expect(row(section(page), "Phone ended chat")).toBeVisible();
    await page.route("**/phone-link/**", (route) => route.abort());
    await page.reload();
    await expect(page.getByText(/^Mac offline\. Read only, from /)).toBeVisible();
    await expect(row(section(page), "Phone ended chat")).toContainText("Ended");
    await expect(newHere(page)).toBeDisabled();
    await page.getByRole("button", { name: "Add or search" }).click();
    await expect(page.getByRole("button", { name: "New conversation needs your Mac" })).toBeDisabled();
    await page.unroute("**/phone-link/**");
    await expect(page.getByText(/^Mac offline/)).toHaveCount(0, { timeout: 25_000 });
    await expect(newHere(page)).toBeEnabled();
  },
};

/** On the page's invented data. */
export const phoneConversationDemoCases = {
  async conversationsLive(page: Page): Promise<void> {
    await demo(page, "conversations");
    await expect(row(page.getByRole("region", { name: "Now" }), "Cups or grams by default?")).toContainText("Question");
    await expect(fold(page)).toContainText("5 live");
    await expect(section(page).locator(".item")).toHaveCount(5);
    await section(page).getByRole("button", { name: /^Show more/ }).click();
    await expect(row(section(page), "Names for the tips page")).toContainText("Active outside Ticketry");
    await expect(row(section(page), "Merge two shopping lists")).toContainText("Failed");
    await row(section(page), "Names for the tips page").click();
    await expect(page.getByText("Find three names for the photo tips page.")).toBeVisible();
    await page.getByRole("button", { name: "Back" }).click();
    await expect(row(section(page), "Names for the tips page")).not.toContainText("Active outside Ticketry");
  },

  async moduleHidden(page: Page): Promise<void> {
    const tabs = page.getByRole("navigation", { name: "Modules" });
    const now = page.getByRole("region", { name: "Now" });
    const expectAll = async () => {
      await expect(tabs.locator("[aria-current=true]")).toContainText("All");
      await expect(tabs.getByRole("button", { name: /^Shopping/ })).toHaveCount(0);
      await expect(row(now, "Untitled conversation").first()).toContainText("Shopping");
      await expect(row(section(page), "Plan a week of dinners")).toBeVisible();
      await expect(section(page).locator(".item").filter({ hasText: "Shopping" })).toHaveCount(0);
    };
    await demo(page, "module-hidden");
    await expectAll();
    await row(now, "Compare two ways to merge").getByRole("button").first().click();
    await page.getByRole("button", { name: "Back" }).click();
    await expectAll();
  },

  async conversationStart(page: Page): Promise<void> {
    await demo(page, "new-conversation");
    await message(page).fill("Which recipes need no oven?");
    await sheet(page).getByRole("button", { name: "Codex", exact: true }).click();
    await start(page).click();
    await expect(page.getByRole("textbox", { name: "Message Codex" })).toBeVisible();
    await expect(page.getByText("Which recipes need no oven?")).toBeVisible();
    await page.getByRole("button", { name: "Back" }).click();
    await expect(row(section(page), "Untitled conversation")).toBeVisible();
    await newHere(page).click();
    await expect(message(page)).toHaveValue("");
  },

  async conversationAgentOff(page: Page): Promise<void> {
    await demo(page, "conversation-agent-off");
    await expect(sheet(page).getByRole("button", { name: "Codex", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(sheet(page).getByText(/^Codex is turned off on your Mac now\./)).toBeVisible();
    await sheet(page).getByRole("button", { name: "Default", exact: true }).click();
    await expect(sheet(page).getByRole("button", { name: "Codex", exact: true })).toHaveCount(0);
    await start(page).click();
    await expect(page.getByRole("textbox", { name: "Message Claude" })).toBeVisible();
  },

  async conversationModuleGone(page: Page): Promise<void> {
    await demo(page, "conversation-module-gone");
    const modules = sheet(page).getByRole("group", { name: "Module" });
    await expect(message(page)).toHaveValue("Which shop is closest?");
    await expect(sheet(page).getByText("Its module is no longer in Ticketry. Choose another one.")).toBeVisible();
    await expect(sheet(page).getByText(/^An agent may already have started there\./)).toBeVisible();
    await expect(modules.getByRole("button", { pressed: true })).toHaveCount(0);
    await expect(start(page)).toBeDisabled();
    await modules.getByRole("button", { name: "Photos" }).click();
    await start(page).click();
    await expect(page.getByRole("textbox", { name: "Message Claude" })).toBeVisible();
    await expect(page.getByRole("banner")).toContainText("Photos");
  },

  async conversationModuleHidden(page: Page): Promise<void> {
    await demo(page, "conversation-module-hidden");
    await expect(sheet(page).getByRole("group", { name: "Module" }).getByRole("button", { pressed: true }))
      .toHaveText("Shopping");
    await message(page).fill("Which shop is closest?");
    await start(page).click();
    await expect(page.getByRole("textbox", { name: "Message Claude" })).toBeVisible();
    await expect(page.getByRole("banner")).toContainText("Shopping");
  },

  async conversationAnswer(page: Page): Promise<void> {
    await demo(page, "conversation-permission");
    await expect(page.getByRole("region", { name: "Permission" })).toBeVisible();
    await page.getByRole("button", { name: "Allow once" }).click();
    await page.getByRole("button", { name: "Next: TKT-949" }).click();
    await page.getByRole("region", { name: "Question" }).getByRole("button", { name: /^An empty message/ }).click();
    await page.getByRole("button", { name: "Next: Cups or grams by default?" }).click();
    await expect(page.getByRole("banner")).toContainText("Cups or grams by default?");
  },

  async conversationRename(page: Page): Promise<void> {
    await demo(page, "conversation-rename");
    const rename = page.getByRole("dialog", { name: "Rename conversation" });
    const name = rename.getByRole("textbox", { name: "Name" });
    await expect(name).toHaveValue("Plan a week of dinners");
    await name.fill(" ");
    await expect(rename.getByRole("button", { name: "Save" })).toBeDisabled();
    await name.fill("Five dinners");
    await page.keyboard.press("Enter");
    await expect(rename).toHaveCount(0);
    await expect(page.getByRole("banner")).toContainText("Five dinners");
    await page.getByRole("button", { name: "Back" }).click();
    await expect(row(section(page), "Five dinners")).toBeVisible();
  },

  async conversationStop(page: Page): Promise<void> {
    await demo(page, "conversation-stop");
    await page.getByRole("dialog").getByRole("button", { name: "Stop agent" }).click();
    await expect(page.getByText("Stopped by you. Files it changed are still on your Mac.")).toBeVisible();
    await page.getByRole("button", { name: "New conversation…" }).click();
    await expect(sheet(page).getByRole("button", { name: "Recipes" })).toHaveAttribute("aria-pressed", "true");
  },

  async conversationEndedUnsent(page: Page): Promise<void> {
    await demo(page, "conversation-ended-unsent");
    const use = page.getByRole("button", { name: "Use in a new conversation" });
    await expect(page.getByText("Keep the names short, please.")).toBeVisible();
    await expect(page.getByText("You had not sent this.")).toBeVisible();
    await expect(page.getByRole("button", { name: /^(Retry|Edit)$/ })).toHaveCount(0);
    await use.first().click();
    await expect(sheet(page).getByRole("button", { name: "Photos" })).toHaveAttribute("aria-pressed", "true");
    await expect(message(page)).toHaveValue("Keep the names short, please.");
    await page.reload();
    await expect(page.getByText("And one with a pun?")).toBeVisible();
    await expect(page.getByText("Keep the names short, please.")).toHaveCount(0);
    await use.click();
    await expect(message(page)).toHaveValue("Keep the names short, please.\nAnd one with a pun?");
    await start(page).click();
    await expect(page.getByRole("textbox", { name: "Message Claude" })).toBeVisible();
    await expect(page.getByRole("banner")).toContainText("Photos");
  },

  async conversationFailed(page: Page): Promise<void> {
    await demo(page, "conversation-failed");
    const reply = page.getByRole("textbox", { name: "Message Claude" });
    await expect(page.getByRole("banner")).toContainText("Failed");
    await expect(page.getByText(/^Claude was overloaded/)).toBeVisible();
    await expect(page.getByRole("button", { name: "New conversation…" })).toHaveCount(0);
    await moreAction(page, "Close chat…");
    const question = page.getByRole("dialog", { name: "Close “Untitled conversation”?" });
    await expect(question).toContainText("This stops Claude.");
    await question.getByRole("button", { name: "Keep it" }).click();
    await reply.fill("Try it again");
    await page.getByRole("button", { name: "Send" }).click();
    await expect(page.getByText("Try it again")).toBeVisible();
    await expect(page.getByRole("banner")).not.toContainText("Failed");
    await moreAction(page, "Stop agent…");
    await page.getByRole("dialog").getByRole("button", { name: "Stop agent" }).click();
    await expect(page.getByText("Stopped by you. Files it changed are still on your Mac.")).toBeVisible();
    await expect(reply).toHaveCount(0);
    await expect(page.getByRole("button", { name: "New conversation…" })).toBeVisible();
  },

  async conversationClose(page: Page): Promise<void> {
    await page.clock.install();
    await demo(page, "conversation-close");
    const question = page.getByRole("dialog", { name: "Close “Plan a week of dinners”?" });
    await expect(question).toContainText("This stops Claude.");
    await question.getByRole("button", { name: "Keep it" }).click();
    await expect(page.getByRole("textbox", { name: "Message Claude" })).toBeVisible();
    await moreAction(page, "Close chat…");
    // The Mac takes its time: from here on nothing can be kept, and the keyboard stays in the sheet.
    await page.clock.pauseAt(Date.now() + 60_000);
    await question.getByRole("button", { name: "Stop and close" }).click();
    await expect(question.getByRole("button", { name: "Closing…" })).toBeDisabled();
    await expect(question.getByRole("button", { name: "Keep it" })).toHaveCount(0);
    await expect(question).toBeFocused();
    await question.getByRole("button", { name: "Hide this" }).click();
    await expect(question).toHaveCount(0);
    await page.clock.resume();
    await expect(page.getByText("Chat closed")).toBeVisible();
    await expect(fold(page)).toContainText("4 live");
    await expect(row(page, "Plan a week of dinners")).toHaveCount(0);
  },
};
