import { expect, test, type Locator, type Page } from "@playwright/test";
import { phoneLinkCode } from "../../scripts/feature-e2e/stackProfile.mjs";
import { createConversationModule, removeConversationModule } from "../conversation-support";
import {
  phoneConversationDemoCases, phoneConversationLinkCases, type PhoneConversationContext,
} from "../phone-conversation-support";
import { padChangesCases } from "../phone-pad-changes-support";
import {
  createPadDocumentsContext, padDocumentCases, removePadDocumentsContext, type PadDocumentsContext,
} from "../phone-pad-documents-support";
import {
  createPadBoardContext, padShellDemoCases, padShellLinkCases, type PadBoardContext,
} from "../phone-pad-shell-support";
import { padTicketDemoCases, padTicketLinkCases } from "../phone-pad-ticket-support";
import { padStateRules } from "../phone-pad-workflow-support";
import { createModule, createWorkItem, getWorkItems, getWorkspace } from "../support";
import { ensureWorkflowFixture } from "../workflow-fixture";
import { featureSuite } from "./featureSuite";

// The board cases run the whole path: the phone page, the Vite proxy, the
// phone link the development adapter serves, and its GraphQL. The browser stack
// has no chat host, so the agent screens use the page's invented data
// (docs/feature-map/phone-app.md).

const BROWSER_PAIRING = "ticketry.phone.browser-pairing:v1";

async function typeCode(page: Page, code: string) {
  await page.goto("/phone.html");
  await page.getByRole("textbox", { name: "Code" }).fill(code);
  await page.getByRole("button", { name: "Connect", exact: true }).click();
}

const home = (page: Page) => page.getByRole("navigation", { name: "Modules" });

async function pair(page: Page) {
  await typeCode(page, phoneLinkCode);
  await expect(home(page)).toBeVisible();
}

async function openModule(page: Page, name: string) {
  const tab = home(page).getByRole("button", { name, exact: true });
  await tab.click();
  await expect(tab).toHaveAttribute("aria-current", "true");
}

/** A ticket's row: its name, its number and how it stands. */
const row = (within: Page | Locator, name: string) =>
  within.getByRole("button").filter({ hasText: name });

async function addMenu(page: Page, choice: "Search tickets" | "New idea" | "New conversation") {
  await page.getByRole("button", { name: "Add or search" }).click();
  await page.getByRole("button", { name: choice }).click();
}

featureSuite("phone-app", { isolation: "suite" }, () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test.describe("the board, through the phone link", () => {
    let projectId: string;
    let moduleName: string;
    let storyTypeId: string;
    let moduleId: string;

    const story = (request: Parameters<typeof createWorkItem>[0], name: string) =>
      createWorkItem(request, projectId, { name, issue_type_id: storyTypeId, parent_id: moduleId });

    test.beforeAll(async ({ request }) => {
      projectId = (await getWorkspace(request)).id;
      const catalog = await ensureWorkflowFixture(request, projectId);
      const typeNamed = (match: (type: { name: string; level: string }) => boolean) =>
        catalog.issue_types.nodes.find(match)!.id;
      storyTypeId = typeNamed((type) => type.name === "Story");
      // No folder, so no move in this suite can start an agent.
      moduleName = `Phone ${crypto.randomUUID().slice(0, 8)}`;
      moduleId = (await createModule(request, projectId, {
        name: moduleName,
        issue_type_id: typeNamed((type) => type.level === "module"),
      })).id;
    });

    test("pairs with the code from the Mac and stays paired after a reload", { tag: "@case-phone-app-pair" }, async ({ page }) => {
      await page.goto("/phone.html");
      await expect(page.getByRole("heading", { name: "Connect your Mac" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Connect", exact: true })).toBeDisabled();
      await pair(page);
      await page.reload();
      await expect(home(page)).toBeVisible();
      await expect(page.getByRole("heading", { name: "Connect your Mac" })).toHaveCount(0);
    });

    test("refuses a wrong code and keeps what was typed", { tag: "@case-phone-app-wrong-code" }, async ({ page }) => {
      await typeCode(page, "ZZZZ-9999");
      await expect(page.getByRole("alert")).toHaveText("That code is wrong, already used or expired. Get a new one on your Mac.");
      await expect(page.getByRole("textbox", { name: "Code" })).toHaveValue("ZZZZ-9999");
      await expect(page.getByRole("button", { name: "Connect", exact: true })).toBeEnabled();
    });

    test("a phone the Mac no longer knows returns to pairing, without its unsent words", { tag: "@case-phone-app-removed" }, async ({ page }) => {
      const message = page.getByRole("textbox", { name: "First message" });
      await pair(page);
      await addMenu(page, "New conversation");
      await message.fill("Phone words for the Mac that removed it");
      await page.keyboard.press("Escape");
      await expect(page.getByText("Draft kept")).toBeVisible();
      // Removing it is a desktop command. To the phone it is a sign-in the Mac
      // refuses, which the phone link really does here.
      await page.evaluate((key) => {
        const saved = JSON.parse(localStorage.getItem(key)!) as { token: string };
        localStorage.setItem(key, JSON.stringify({ ...saved, token: "not-a-sign-in" }));
      }, BROWSER_PAIRING);
      await page.reload();
      await expect(page.getByRole("heading", { name: "Connect your Mac" })).toBeVisible();
      await expect(page.getByRole("status")).toContainText("Pair again to continue.");

      await pair(page);
      await addMenu(page, "New conversation");
      await expect(message).toHaveValue("");
    });

    test("home lists the modules, then one module's tickets by state", { tag: "@case-phone-app-home" }, async ({ page, request }) => {
      const ticket = await story(request, "Phone listed ticket");
      await pair(page);
      await expect(page.getByRole("region", { name: "Now" })).toContainText("Nothing running");
      await row(page.getByRole("region", { name: "Modules" }), moduleName).click();
      await expect(home(page).getByRole("button", { name: moduleName })).toHaveAttribute("aria-current", "true");
      const ideas = page.getByRole("region", { name: "Ideas", exact: true });
      await expect(row(ideas, "Phone listed ticket")).toContainText(ticket.sequence_id);
      await ideas.getByRole("button", { name: /^Ideas/ }).click();
      await expect(row(ideas, "Phone listed ticket")).toHaveCount(0);
    });

    test("a module with no folder and no tickets says so", { tag: "@case-phone-app-empty-module" }, async ({ page, request }) => {
      const catalog = await ensureWorkflowFixture(request, projectId);
      const empty = await createModule(request, projectId, {
        name: `Phone empty ${crypto.randomUUID().slice(0, 8)}`,
        issue_type_id: catalog.issue_types.nodes.find((type) => type.level === "module")!.id,
      });
      await pair(page);
      await openModule(page, empty.name);
      await expect(page.getByText("No folder linked. Link one on your Mac to start work here.")).toBeVisible();
      await expect(page.getByText("No tickets here yet.")).toBeVisible();
    });

    test("an idea is kept while it is written, then saved to its module", { tag: "@case-phone-app-capture-idea" }, async ({ page, request }) => {
      await pair(page);
      await openModule(page, moduleName);
      await addMenu(page, "New idea");
      const sheet = page.getByRole("dialog", { name: "New idea" });
      await expect(sheet.getByRole("button", { name: "Save to Ideas" })).toBeDisabled();
      await sheet.getByRole("textbox", { name: "Idea" }).fill("Phone captured idea");
      await sheet.getByRole("textbox", { name: "Details" }).fill("Written away from the desk.");
      await page.keyboard.press("Escape");
      await expect(sheet).toHaveCount(0);
      await expect(page.getByText("Draft kept")).toBeVisible();

      await addMenu(page, "New idea");
      await expect(sheet.getByRole("textbox", { name: "Idea" })).toHaveValue("Phone captured idea");
      await sheet.getByRole("button", { name: "Save to Ideas" }).click();
      await expect(page.getByText(`Saved to ${moduleName}`)).toBeVisible();
      await row(page.getByRole("region", { name: "Ideas", exact: true }), "Phone captured idea").click();
      await expect(page.getByRole("heading", { name: "Phone captured idea" })).toBeVisible();
      await expect(page.getByText("Written away from the desk.")).toBeVisible();
      const saved = (await getWorkItems(request, projectId)).filter((item) => item.name === "Phone captured idea");
      expect(saved).toHaveLength(1);
    });

    test("search finds a ticket and Back returns to the hits", { tag: "@case-phone-app-search" }, async ({ page, request }) => {
      await story(request, "Phone findable walrus");
      await pair(page);
      await addMenu(page, "Search tickets");
      const query = page.getByRole("textbox", { name: "Search all tickets" });
      await query.fill("walrus");
      await row(page, "Phone findable walrus").click();
      await expect(page.getByRole("heading", { name: "Phone findable walrus" })).toBeVisible();
      await page.getByRole("button", { name: "Back" }).click();
      await expect(query).toHaveValue("walrus");
      await expect(row(page, "Phone findable walrus")).toBeVisible();
    });

    test("a search with no hits offers its words as a new idea", { tag: "@case-phone-app-search-empty" }, async ({ page }) => {
      await pair(page);
      await addMenu(page, "Search tickets");
      await page.getByRole("textbox", { name: "Search all tickets" }).fill("qqxxzzv");
      await expect(page.getByText("No tickets match “qqxxzzv”.")).toBeVisible();
      await page.getByRole("button", { name: "Save it as a new idea" }).click();
      await expect(page.getByRole("dialog", { name: "New idea" }).getByRole("textbox", { name: "Idea" })).toHaveValue("qqxxzzv");
    });

    test("moves a ticket, and disables the moves its workflow does not allow", { tag: "@case-phone-app-move" }, async ({ page, request }) => {
      const ticket = await story(request, "Phone moving ticket");
      await pair(page);
      await openModule(page, moduleName);
      await row(page.getByRole("region", { name: "Ideas", exact: true }), "Phone moving ticket").click();
      await page.getByRole("button", { name: "Move from Ideas" }).click();
      const sheet = page.getByRole("dialog", { name: /^Move / });
      await expect(sheet.getByRole("button", { name: /^Ideas/ })).toHaveAttribute("aria-current", "true");
      const done = sheet.getByRole("button", { name: /^Done/ });
      await expect(done).toBeDisabled();
      await expect(done).toContainText("Cannot move here from Ideas.");
      await sheet.getByRole("button", { name: /^Grill/ }).click();
      await expect(page.getByText("Moved to Grill")).toBeVisible();
      await expect(page.getByRole("button", { name: "Move from Grill" })).toBeVisible();

      const catalog = await ensureWorkflowFixture(request, projectId);
      const grill = catalog.states.nodes.find((state) => state.name === "Grill")!.id;
      const saved = (await getWorkItems(request, projectId)).find((item) => item.id === ticket.id);
      expect(saved?.state_id).toBe(grill);
    });

    test("closing the move sheet moves nothing", { tag: "@case-phone-app-move-cancel" }, async ({ page, request }) => {
      await story(request, "Phone staying ticket");
      await pair(page);
      await openModule(page, moduleName);
      await row(page.getByRole("region", { name: "Ideas", exact: true }), "Phone staying ticket").click();
      await page.getByRole("button", { name: "Move from Ideas" }).click();
      await expect(page.getByRole("dialog", { name: /^Move / })).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog", { name: /^Move / })).toHaveCount(0);
      await page.reload();
      await expect(page.getByRole("button", { name: "Move from Ideas" })).toBeVisible();
    });

    test("a module with no folder cannot start a ticket and says why", { tag: "@case-phone-app-start-blocked" }, async ({ page, request }) => {
      await story(request, "Phone unstartable ticket");
      await pair(page);
      await openModule(page, moduleName);
      await row(page.getByRole("region", { name: "Ideas", exact: true }), "Phone unstartable ticket").click();
      await page.getByRole("button", { name: "Start…" }).click();
      const sheet = page.getByRole("dialog", { name: /^Start / });
      await expect(sheet.locator(".warn")).toContainText(/folder/i);
      await sheet.getByRole("button", { name: "Close" }).click();
      await expect(sheet).toHaveCount(0);
    });

    test("an unreachable Mac leaves its last board on screen and locks changes", { tag: "@case-phone-app-offline" }, async ({ page, request }) => {
      await story(request, "Phone ticket kept offline");
      await pair(page);
      await openModule(page, moduleName);
      const ideas = page.getByRole("region", { name: "Ideas", exact: true });
      await expect(row(ideas, "Phone ticket kept offline")).toBeVisible();
      await page.route("**/phone-link/**", (route) => route.abort());
      await page.reload();
      await expect(page.getByText(/^Mac offline\. Read only, from /)).toBeVisible();
      await expect(row(ideas, "Phone ticket kept offline")).toBeVisible();
      await page.getByRole("button", { name: "Add or search" }).click();
      await expect(page.getByRole("button", { name: /^New idea/ })).toBeDisabled();

      await page.unroute("**/phone-link/**");
      await expect(page.getByText(/^Mac offline/)).toHaveCount(0, { timeout: 25_000 });
      await expect(page.getByRole("button", { name: "New idea", exact: true })).toBeEnabled();
    });

    test.describe("conversations", () => {
      let context: PhoneConversationContext["context"];
      const phone = (): PhoneConversationContext =>
        ({ pair, openModule, context, folderless: { id: moduleId, name: moduleName } });

      test.beforeAll(async ({ request }) => {
        context = await createConversationModule(request);
      });
      test.afterAll(async () => {
        if (context) await removeConversationModule(context.folder);
      });

      test("lists chats and never a terminal, by module and on All, and stays folded", { tag: "@case-phone-app-conversations" }, async ({ page, request }) => {
        test.setTimeout(60_000);
        await phoneConversationLinkCases.conversations(page, phone(), request);
      });

      test("a start keeps its draft and its request when no chat host runs", { tag: "@case-phone-app-conversation-refused" }, async ({ page, request }) => {
        await phoneConversationLinkCases.conversationRefused(page, phone(), request);
      });

      test("a repeated start that failed or was closed keeps its message and asks anew", { tag: "@case-phone-app-conversation-settled" }, async ({ page }) => {
        await phoneConversationLinkCases.conversationSettled(page, phone());
      });

      test("a module without conversations says so, and without a folder why none can start", { tag: "@case-phone-app-conversation-no-folder" }, async ({ page }) => {
        await phoneConversationLinkCases.conversationNoFolder(page, phone());
      });

      test("a close the Mac refuses keeps the chat and says why", { tag: "@case-phone-app-conversation-close-refused" }, async ({ page }) => {
        await phoneConversationLinkCases.conversationCloseRefused(page, phone());
      });

      test("an ended chat that cannot be read says why, and shows it after Try again", { tag: "@case-phone-app-conversation-ended-unread" }, async ({ page }) => {
        await phoneConversationLinkCases.conversationEndedUnread(page, phone());
      });

      test("the last known conversations stay while the Mac is away, and none can start", { tag: "@case-phone-app-conversations-offline" }, async ({ page }) => {
        await phoneConversationLinkCases.conversationsOffline(page, phone());
      });
    });
  });

  test("the Mac's own setting is not offered in browser development", { tag: "@case-phone-app-mac-setting-desktop-only" }, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto("/");
    await expect(page.getByTestId("module-workspace-region")).toBeVisible();
    await page.getByRole("button", { name: "Open Settings" }).click();
    const dialog = page.getByRole("dialog", { name: "Studio settings" });
    await dialog.getByRole("tab", { name: "Phone and iPad", exact: true }).click();
    await expect(dialog.getByRole("region", { name: "Phone and iPad", exact: true })).toBeVisible();
    await expect(dialog.getByRole("region", { name: "Ticketry on your phone and iPad" })).toHaveCount(0);
  });

  test.describe("agents, on the page's invented data", () => {
    const demo = (page: Page, scenario: string) => page.goto(`/phone.html?demo=${scenario}`);
    const reply = (page: Page) => page.getByRole("textbox", { name: "Message Claude" });

    test("a start asks first and opens the new agent", { tag: "@case-phone-app-start" }, async ({ page }) => {
      await demo(page, "start");
      const sheet = page.getByRole("dialog", { name: /^Start / });
      await expect(sheet.getByText("Stays in Implement")).toBeVisible();
      await sheet.getByRole("button", { name: "Codex", exact: true }).click();
      await sheet.getByRole("button", { name: "Start Codex" }).click();
      await expect(page.getByText(/^Starting TKT-803/)).toBeVisible();
      await page.getByRole("button", { name: "Open agent" }).click();
      await expect(page.getByRole("textbox", { name: "Message Codex" })).toBeVisible();
    });

    test("closing the start sheet starts nothing", { tag: "@case-phone-app-start-cancel" }, async ({ page }) => {
      await demo(page, "start");
      await expect(page.getByRole("dialog", { name: /^Start / })).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Start…" })).toBeVisible();
    });

    test("Stop asks first, then ends the agent", { tag: "@case-phone-app-stop" }, async ({ page }) => {
      await demo(page, "working");
      await page.getByRole("button", { name: "Stop agent" }).click();
      const sheet = page.getByRole("dialog", { name: "Stop Claude on TKT-951?" });
      await sheet.getByRole("button", { name: "Keep running" }).click();
      await expect(sheet).toHaveCount(0);
      await expect(reply(page)).toBeVisible();
      await page.getByRole("button", { name: "Stop agent" }).click();
      await sheet.getByRole("button", { name: "Stop agent" }).click();
      await expect(page.getByText("Stopped by you. Files it changed are still on your Mac.")).toBeVisible();
      await expect(page.getByRole("button", { name: "Start again…" })).toBeVisible();
    });

    test("a reply is kept until it is sent, then joins the chat", { tag: "@case-phone-app-reply" }, async ({ page }) => {
      await demo(page, "working");
      await reply(page).fill("Keep the hook in one file.");
      await page.reload();
      await expect(reply(page)).toHaveValue("Keep the hook in one file.");
      await page.getByRole("button", { name: "Send" }).click();
      await expect(reply(page)).toHaveValue("");
      await expect(page.getByText("Keep the hook in one file.")).toBeVisible();
    });

    test("a reply the Mac cannot confirm yet stays, also after a reload", { tag: "@case-phone-app-reply-unconfirmed" }, async ({ page }) => {
      await demo(page, "send-unconfirmed");
      const waiting = (words: string) =>
        page.locator(".entry.person").filter({ hasText: words }).getByRole("status");
      const text = "Your Mac has it, but the agent may not yet";
      await expect(waiting("Also cover the sidebar")).toHaveText(text);
      await reply(page).fill("And the footer.");
      await page.getByRole("button", { name: "Send" }).click();
      await expect(waiting("And the footer.")).toHaveText(text);
      await page.reload();
      await expect(waiting("Also cover the sidebar")).toHaveText(text);
      await expect(waiting("And the footer.")).toHaveText(text);
      await expect(page.getByRole("button", { name: /^(Retry|Edit)$/ })).toHaveCount(0);
    });

    test("a failed reply stays when an older message says the same", { tag: "@case-phone-app-reply-repeated" }, async ({ page }) => {
      await demo(page, "send-failed-repeated");
      const said = page.locator(".entry.person").filter({ hasText: "Continue" });
      await expect(said).toHaveCount(2);
      await expect(said.last()).toContainText("Your Mac did not answer.");
      await expect(said.last().getByRole("button", { name: "Edit" })).toBeVisible();
      await said.last().getByRole("button", { name: "Retry" }).click();
      await expect(page.getByRole("button", { name: "Retry" })).toHaveCount(0);
      await expect(said).toHaveCount(2);
      await expect(said.last()).toHaveText("Continue");
    });

    test("a failed agent shows why, can start again and can be cleared", { tag: "@case-phone-app-failed" }, async ({ page }) => {
      await demo(page, "failed");
      await expect(page.getByText(/^Not signed in\./)).toBeVisible();
      await page.getByRole("button", { name: "Start again…" }).click();
      await expect(page.getByRole("dialog", { name: "Start TKT-721" })).toBeVisible();
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "More actions" }).click();
      await page.getByRole("button", { name: "Clear failed agent…" }).click();
      await page.getByRole("button", { name: "Clear", exact: true }).click();
      await expect(page.getByText("Agent cleared")).toBeVisible();
    });

    test("a question is answered with one of its choices", { tag: "@case-phone-app-question" }, async ({ page }) => {
      await demo(page, "question");
      const question = page.getByRole("region", { name: "Question" });
      await expect(question).toContainText("what should the picker show?");
      await expect(page.getByRole("textbox", { name: "Type an answer" })).toBeVisible();
      await question.getByRole("button", { name: /^An empty message/ }).click();
      await expect(question).toHaveCount(0);
      await expect(page.getByText("An empty message", { exact: true })).toBeVisible();
    });

    test("a permission shows what the agent wants and takes a decision", { tag: "@case-phone-app-permission" }, async ({ page }) => {
      await demo(page, "permission");
      const permission = page.getByRole("region", { name: "Permission" });
      await expect(permission).toContainText("open ./dist/Ticketry.app");
      await expect(page.getByRole("button", { name: "Allow for this chat" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Deny" })).toBeVisible();
      await page.getByRole("button", { name: "Allow once" }).click();
      await expect(permission).toHaveCount(0);
    });

    test("a question nobody waits on any more says to open it on the Mac", { tag: "@case-phone-app-question-closed" }, async ({ page }) => {
      await demo(page, "closed");
      const question = page.getByRole("region", { name: "Question" });
      await expect(question).toContainText("Open it in Ticketry on your Mac to answer.");
      await expect(question.getByRole("button")).toHaveCount(0);
    });

    test("an agent on another Mac is shown and not steered", { tag: "@case-phone-app-other-mac" }, async ({ page }) => {
      await demo(page, "other-mac");
      await expect(page.getByText("Runs on MacBook Pro. Open it there.")).toBeVisible();
      await expect(page.getByRole("textbox")).toHaveCount(0);
      await expect(page.getByRole("button", { name: /Stop/ })).toHaveCount(0);
    });

    test("different versions ask for an update", { tag: "@case-phone-app-needs-update" }, async ({ page }) => {
      await demo(page, "needs-update");
      await expect(page.getByRole("heading", { name: "Update needed" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
    });

    test("live conversations stand in Now and on All, five until Show more", { tag: "@case-phone-app-conversations-live" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationsLive(page);
    });

    test("a phone last open on a module the Mac hides opens on All", { tag: "@case-phone-app-module-hidden" }, async ({ page }) => {
      await phoneConversationDemoCases.moduleHidden(page);
    });

    test("a conversation starts from the + menu and opens its chat", { tag: "@case-phone-app-conversation-start" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationStart(page);
    });

    test("a start whose agent was turned off keeps that agent until another is picked", { tag: "@case-phone-app-conversation-agent-off" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationAgentOff(page);
    });

    test("a start whose module was removed waits for another one", { tag: "@case-phone-app-conversation-module-gone" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationModuleGone(page);
    });

    test("a new conversation in a module the Mac hides shows where it goes", { tag: "@case-phone-app-conversation-module-hidden" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationModuleHidden(page);
    });

    test("after an answer the next one waiting is offered, ticket or conversation", { tag: "@case-phone-app-conversation-answer" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationAnswer(page);
    });

    test("a conversation is renamed, and an empty name is not a name", { tag: "@case-phone-app-conversation-rename" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationRename(page);
    });

    test("a stopped conversation offers a new one in its module", { tag: "@case-phone-app-conversation-stop" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationStop(page);
    });

    test("words an ended conversation never got go into a new one", { tag: "@case-phone-app-conversation-ended-unsent" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationEndedUnsent(page);
    });

    test("a conversation goes on after a failed step, and is over once stopped", { tag: "@case-phone-app-conversation-failed" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationFailed(page);
    });

    test("Close chat asks first, then takes the chat off the list", { tag: "@case-phone-app-conversation-close" }, async ({ page }) => {
      await phoneConversationDemoCases.conversationClose(page);
    });
  });

  test.describe("the board on an iPad", () => {
    let board: PadBoardContext;
    const pad = () => ({ ...board, pair });
    test.beforeAll(async ({ request }) => { board = await createPadBoardContext(request); });

    test("modules open and close here only, with Undo, and stay so after a reload", { tag: "@case-phone-app-pad-modules" }, async ({ page, request }) => {
      await padShellLinkCases.modules(page, pad(), request);
    });

    test("turning, narrowing, widening and a restart keep the open ticket", { tag: "@case-phone-app-pad-place" }, async ({ page, request }) => {
      await padShellLinkCases.place(page, pad(), request);
    });

    test("the list takes an idea, searches, unfolds a Story and remembers a fold", { tag: "@case-phone-app-pad-list" }, async ({ page, request }) => {
      await padShellLinkCases.list(page, pad(), request);
    });

    test("without the Mac the board stays, words are kept and changes are locked", { tag: "@case-phone-app-pad-offline" }, async ({ page, request }) => {
      test.setTimeout(60_000);
      await padShellLinkCases.offline(page, pad(), request);
    });

    test("one state's rules are saved for a ticket type, and never over newer ones", { tag: "@case-phone-app-pad-rules" }, async ({ page, request }) => {
      await padStateRules(page, pad(), request);
    });

    test("after several answers in Now there is one way back", { tag: "@case-phone-app-pad-now" }, async ({ page }) => {
      await padShellDemoCases.now(page);
    });

    test("a folded state still counts who waits in it", { tag: "@case-phone-app-pad-folded-waiting" }, async ({ page }) => {
      await padShellDemoCases.foldedWaiting(page);
    });

    test("upright, the list slides over the ticket and gives focus back", { tag: "@case-phone-app-pad-sliding-list" }, async ({ page }) => {
      await padShellDemoCases.slidingList(page);
    });
  });

  test.describe("a whole ticket on an iPad", () => {
    test.use({ viewport: { width: 1194, height: 834 } });

    test("a description is previewed and saved, and asks when it changed on the Mac meanwhile", { tag: "@case-phone-app-pad-description" }, async ({ page, request }) => {
      await padTicketLinkCases.describe({ page, request, pair });
    });

    test("words being written survive turning, a narrow window and a restart", { tag: "@case-phone-app-pad-draft" }, async ({ page, request }) => {
      await padTicketLinkCases.draft({ page, request, pair });
    });

    test("title, next state, type and parent are changed from the header", { tag: "@case-phone-app-pad-ticket-header" }, async ({ page, request }) => {
      await padTicketLinkCases.header({ page, request, pair });
    });

    test("sub-tickets, blockers and the place in the list", { tag: "@case-phone-app-pad-ticket-relations" }, async ({ page, request }) => {
      await padTicketLinkCases.relations({ page, request, pair });
    });

    test("a ticket is deleted only after a question, and never with sub-tickets", { tag: "@case-phone-app-pad-ticket-delete" }, async ({ page, request }) => {
      await padTicketLinkCases.remove({ page, request, pair });
    });

    test("a review finding shows its place, and is cancelled after a question", { tag: "@case-phone-app-pad-finding" }, async ({ page, request }) => {
      await padTicketLinkCases.finding({ page, request, pair });
    });

    test("a start takes a kind, a model and a message", { tag: "@case-phone-app-pad-start" }, async ({ page }) => {
      await padTicketDemoCases.start(page);
    });

    test("several chats on one ticket are tabs with their own replies", { tag: "@case-phone-app-pad-several-chats" }, async ({ page }) => {
      await padTicketDemoCases.severalChats(page);
    });

    test("an earlier chat is read, and a terminal agent resumed", { tag: "@case-phone-app-pad-earlier-chats" }, async ({ page }) => {
      await padTicketDemoCases.earlier(page);
    });
  });

  test.describe("documents on an iPad", () => {
    test.use({ viewport: { width: 1194, height: 834 } });
    let context: PadDocumentsContext;
    test.beforeAll(async ({ request }) => { context = await createPadDocumentsContext(request); });
    test.afterAll(async () => { if (context) await removePadDocumentsContext(context); });

    test("a Markdown document is read formatted, keeps its place, and comes and goes by itself", { tag: "@case-phone-app-pad-document" }, async ({ page, request }) => {
      await padDocumentCases.markdown(page, request, { context, pair });
    });

    test("a design runs with its scripts and images and reaches nothing of the app", { tag: "@case-phone-app-pad-design" }, async ({ page, request }) => {
      await padDocumentCases.design(page, request, { context, pair });
    });

    test("an edited document is saved to its file, and asks when the file changed meanwhile", { tag: "@case-phone-app-pad-document-edit" }, async ({ page, request }) => {
      await padDocumentCases.edit(page, request, { context, pair });
    });

    test("attachments open in the app and leave the ticket after a question", { tag: "@case-phone-app-pad-attachments" }, async ({ page, request }) => {
      await padDocumentCases.attachments(page, request, { context, pair });
    });

    test("a document says it needs the Mac when it is away", { tag: "@case-phone-app-pad-documents-offline" }, async ({ page }) => {
      await padDocumentCases.offline(page);
    });
  });

  test.describe("changes and Git on an iPad", () => {
    test.use({ viewport: { width: 1194, height: 834 } });

    test("a worktree is created once its folder is trusted, and discarded after a question", { tag: "@case-phone-app-pad-worktree" }, async ({ page, request }) => {
      await padChangesCases.worktree({ page, request, pair });
    });

    test("the module's folder and a worktree are read file by file, and a commit takes what is not committed", { tag: "@case-phone-app-pad-changes" }, async ({ page, request }) => {
      await padChangesCases.review({ page, request, pair });
    });

    test("a cancelled merge moves nothing, a confirmed one moves the branch once and no ticket", { tag: "@case-phone-app-pad-merge" }, async ({ page, request }) => {
      await padChangesCases.merge({ page, request, pair });
    });

    test("a merge the branches have outrun is refused and shown anew", { tag: "@case-phone-app-pad-merge-out-of-date" }, async ({ page, request }) => {
      await padChangesCases.outOfDate({ page, request, pair });
    });

    test("a conflict resolved on the Mac is finished here", { tag: "@case-phone-app-pad-conflict-finish" }, async ({ page, request }) => {
      await padChangesCases.conflictFinished({ page, request, pair });
    });

    test("an abort after the Mac finished reports the completed merge", { tag: "@case-phone-app-pad-conflict-elsewhere" }, async ({ page, request }) => {
      await padChangesCases.conflictSettledElsewhere({ page, request, pair });
    });

    test("a conflict is aborted and leaves the folder as it was", { tag: "@case-phone-app-pad-conflict-abort" }, async ({ page, request }) => {
      await padChangesCases.conflictAborted({ page, request, pair });
    });

    test("after the Mac was away the merge is read again before it can be confirmed", { tag: "@case-phone-app-pad-merge-offline" }, async ({ page, request }) => {
      test.setTimeout(90_000);
      await padChangesCases.offline({ page, request, pair });
    });
  });
});
