import { expect, type APIRequestContext, type Page } from "@playwright/test";
import {
  TransitionWorkTrackerWorkItemDocument, UpdateWorkTrackerWorkItemDetailsDocument,
} from "../src/features/work-items/generated/workItems.documents";
import { createModule, createWorkItem, getWorkItem, getWorkItems, getWorkspace, graphql } from "./support";
import { ensureWorkflowFixture } from "./workflow-fixture";

/**
 * A whole ticket on an iPad. Its words, place and relations are changed over
 * the real phone link; its module has no folder, so nothing here starts an
 * agent. Agents, and what is done with them, use the page's invented data.
 */
interface PadTicketCase {
  readonly page: Page;
  readonly request: APIRequestContext;
  readonly pair: (page: Page) => Promise<void>;
}

const SIDEWAYS = { width: 1194, height: 834 };
const UPRIGHT = { width: 834, height: 1194 };
const BESIDE = { width: 390, height: 844 };

const button = (page: Page, name: string | RegExp) =>
  page.getByRole("button", typeof name === "string" ? { name, exact: true } : { name });
const section = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const sheet = (page: Page) => page.getByRole("dialog");
const title = (page: Page) => page.getByRole("heading", { level: 1 });
const box = (page: Page) => page.getByRole("textbox", { name: "Description", exact: true });
const demo = (page: Page, scenario: string) => page.goto(`/phone.html?demo=${scenario}`);

/** Opens one of the actions of the ticket on screen. */
async function action(page: Page, name: RegExp): Promise<void> {
  await button(page, /^Actions for /).click();
  await sheet(page).getByRole("button", { name }).click();
}

/** A module of its own, and what the cases put in it. */
async function board(request: APIRequestContext) {
  const projectId = (await getWorkspace(request)).id;
  const catalog = await ensureWorkflowFixture(request, projectId);
  const typeId = (name: string) => catalog.issue_types.nodes.find((type) => type.name === name)!.id;
  const stateId = (name: string) => catalog.states.nodes.find((state) => state.name === name)!.id;
  const id = crypto.randomUUID().slice(0, 8);
  const newModule = (name: string) => createModule(request, projectId, {
    name: `${name} ${id}`,
    issue_type_id: catalog.issue_types.nodes.find(({ level }) => level === "module")!.id,
  });
  const module = await newModule("Pad ticket");
  const add = (name: string, body: { type?: string; parent?: string; description?: string } = {}) =>
    createWorkItem(request, projectId, {
      name: `${name} ${id}`,
      issue_type_id: typeId(body.type ?? "Story"),
      parent_id: body.parent ?? module.id,
      description: body.description,
    });
  /** Tickets are born in their workflow's first state, and go on from there. */
  const move = async (ticket: { id: string }, ...states: string[]) => {
    for (const state of states) {
      await graphql(request, TransitionWorkTrackerWorkItemDocument, { id: ticket.id, targetStateId: stateId(state) });
    }
  };
  return { projectId, module, newModule, add, move, typeId, stateId };
}

async function openTicket({ page, pair }: PadTicketCase, module: { name: string }, ticket: { name: string }) {
  await page.setViewportSize(SIDEWAYS);
  await pair(page);
  await page.getByRole("navigation", { name: "Modules" }).getByRole("button", { name: module.name, exact: true }).click();
  await page.getByRole("complementary").getByRole("button").filter({ hasText: ticket.name }).click();
  await expect(title(page)).toHaveText(ticket.name);
}

const description = async (request: APIRequestContext, id: string) => (await getWorkItem(request, id)).description;

/** Over the phone link and the Mac's real board. */
export const padTicketLinkCases = {
  /** Written, looked at, saved; and never over a text that changed on the Mac meanwhile. */
  async describe(one: PadTicketCase) {
    const { page, request } = one;
    const { module, add } = await board(request);
    const ticket = await add("Described", { description: "First words." });
    await openTicket(one, module, ticket);
    const onMac = (text: string) =>
      graphql(request, UpdateWorkTrackerWorkItemDetailsDocument, { id: ticket.id, description: text });

    await section(page, "Description").getByRole("button", { name: "Edit" }).click();
    await expect(box(page)).toHaveValue("First words.");
    await box(page).fill("Now with **weight**.");
    await button(page, "Preview").click();
    await expect(section(page, "Preview").locator("strong")).toHaveText("weight");
    expect(await description(request, ticket.id)).toBe("First words.");
    await button(page, "Save").click();
    await expect(section(page, "Description").locator("strong")).toHaveText("weight");
    expect(await description(request, ticket.id)).toBe("Now with **weight**.");

    for (const [choice, mine, theirs, stays] of [
      ["Keep mine", "iPad 1", "Mac 1", "iPad 1"],
      ["Take the Mac’s", "iPad 2", "Mac 2", "Mac 2"],
    ] as const) {
      await section(page, "Description").getByRole("button", { name: "Edit" }).click();
      await box(page).fill(mine);
      await onMac(theirs);
      await button(page, "Save").click();
      await expect(section(page, "Yours")).toContainText(mine);
      await expect(section(page, "On your Mac")).toContainText(theirs);
      expect(await description(request, ticket.id)).toBe(theirs);
      await button(page, choice).click();
      await expect(section(page, "Description")).toContainText(stays);
      expect(await description(request, ticket.id)).toBe(stays);
    }
  },

  /** A draft survives turning, a narrow window and a restart. */
  async draft(one: PadTicketCase) {
    const { page, request } = one;
    const { module, add } = await board(request);
    const ticket = await add("Drafted", { description: "Before." });
    await openTicket(one, module, ticket);
    await section(page, "Description").getByRole("button", { name: "Edit" }).click();
    await box(page).fill("In the middle of a");
    await page.setViewportSize(UPRIGHT);
    await expect(box(page)).toHaveValue("In the middle of a");
    await page.setViewportSize(BESIDE);
    await expect(page.getByRole("heading", { name: ticket.name })).toBeVisible();
    await expect(box(page)).toHaveCount(0);
    await page.setViewportSize(SIDEWAYS);
    await expect(box(page)).toHaveValue("In the middle of a");
    await box(page).fill("In the middle of a thought");

    await page.reload();
    await expect(section(page, "Description")).toContainText("You changed this and did not save it.");
    await button(page, "Continue editing").click();
    await expect(box(page)).toHaveValue("In the middle of a thought");
    expect(await description(request, ticket.id)).toBe("Before.");
    await button(page, "Discard…").click();
    await button(page, "Throw away").click();
    await expect(section(page, "Description")).toContainText("Before.");
    await expect(button(page, "Continue editing")).toHaveCount(0);
  },

  /** Title, state, type and parent, each on the Mac afterwards; the history tells of the move. */
  async header(one: PadTicketCase) {
    const { page, request } = one;
    const { module, newModule, add, typeId, stateId } = await board(request);
    const elsewhere = await newModule("Pad elsewhere");
    const ticket = await add("Headed");
    const parent = await add("Parent");
    await openTicket(one, module, ticket);

    await button(page, "Edit title").click();
    await page.getByRole("textbox", { name: "Title" }).fill(`Renamed ${ticket.name}`);
    await page.keyboard.press("Enter");
    await expect(title(page)).toHaveText(`Renamed ${ticket.name}`);
    await expect(button(page, "Edit title")).toBeFocused();

    await button(page, /^Move to Grill/).click();
    await expect(button(page, "Move from Grill")).toBeVisible();
    await expect(section(page, "History")).toContainText("Moved from Ideas to Grill");

    await action(page, /^Change type/);
    await sheet(page).getByRole("button", { name: "Implementation", exact: true }).click();
    await expect(sheet(page)).toHaveCount(0);

    await action(page, /^Change parent/);
    await page.getByRole("textbox", { name: "Find a ticket" }).fill(parent.name);
    await sheet(page).getByRole("button", { name: new RegExp(`^${parent.name}`) }).click();
    await expect(page.getByRole("main").or(page.locator("header.work-head"))
      .getByRole("button", { name: parent.name })).toBeVisible();
    expect(await getWorkItem(request, ticket.id)).toMatchObject({
      name: `Renamed ${ticket.name}`, parent_id: parent.id,
      issue_type_id: typeId("Implementation"), state_id: stateId("Grill"),
    });

    await action(page, /^Change parent/);
    await sheet(page).getByRole("button", { name: new RegExp(`^${elsewhere.name}`) }).click();
    await expect(sheet(page)).toHaveCount(0);
    await expect.poll(async () => (await getWorkItem(request, ticket.id)).parent_id).toBe(elsewhere.id);
  },

  /** Sub-tickets, what the ticket waits for, and its place in the list. */
  async relations(one: PadTicketCase) {
    const { page, request } = one;
    const { projectId, module, add } = await board(request);
    // The newest ticket stands first.
    const other = await add("Other");
    const ticket = await add("Related");
    await openTicket(one, module, ticket);

    await button(page, "Add a sub-ticket").click();
    await page.getByRole("textbox", { name: "Name of the sub-ticket" }).fill("A smaller part");
    await page.keyboard.press("Enter");
    const child = section(page, "Sub-tickets").getByRole("button", { name: /^A smaller part/ });
    await expect(child).toBeVisible();
    const parts = (await getWorkItems(request, projectId)).filter((row) => row.parent_id === ticket.id);
    expect(parts.map((row) => row.name)).toEqual(["A smaller part"]);
    await section(page, "Sub-tickets").getByRole("button", { name: /^Move \S+ from Implement$/ }).click();
    await sheet(page).getByRole("button", { name: /^Review/ }).click();
    await expect(section(page, "Sub-tickets").getByRole("button", { name: /^Move \S+ from Review$/ })).toBeVisible();

    await button(page, "Add a ticket to wait for").click();
    await page.getByRole("textbox", { name: "Find a ticket" }).fill(other.name);
    await sheet(page).getByRole("button", { name: new RegExp(`^${other.name}`) }).click();
    const stop = section(page, "Waits for").getByRole("button", { name: /^Stop waiting for/ });
    await expect(stop).toBeVisible();
    // The other way round they would wait for each other.
    await section(page, "Waits for").getByRole("button", { name: new RegExp(`^${other.name}`) }).click();
    await expect(title(page)).toHaveText(other.name);
    await button(page, "Add a ticket to wait for").click();
    await page.getByRole("textbox", { name: "Find a ticket" }).fill(ticket.name);
    await expect(sheet(page).getByRole("button", { name: new RegExp(`^${ticket.name}`) })).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    await page.goBack();
    await expect(title(page)).toHaveText(ticket.name);
    await stop.click();
    await expect(section(page, "Waits for")).toContainText("Nothing. It can start any time.");

    await button(page, /^Actions for /).click();
    const place = sheet(page).getByRole("status");
    await expect(place).toHaveText("Number 1 of 2 in Ideas");
    await sheet(page).getByRole("button", { name: "Move down" }).click();
    await expect(place).toHaveText("Number 2 of 2 in Ideas");
    await expect(page.getByRole("complementary").getByRole("button").filter({ hasText: /^(Related|Other)/ }).first())
      .toContainText(other.name);
    await sheet(page).getByRole("button", { name: "Move to top" }).click();
    await expect(place).toHaveText("Number 1 of 2 in Ideas");
  },

  /** Asks first, with Cancel in focus, and never with sub-tickets. */
  async remove(one: PadTicketCase) {
    const { page, request } = one;
    const { projectId, module, add } = await board(request);
    const ticket = await add("Deleted");
    const child = await add("Part", { parent: ticket.id });
    const names = async () => (await getWorkItems(request, projectId)).map((row) => row.name);
    await openTicket(one, module, ticket);
    await button(page, /^Actions for /).click();
    await expect(sheet(page).getByRole("button", { name: /^Delete/ })).toBeDisabled();
    await expect(sheet(page)).toContainText("It has sub-tickets. Delete or move those first.");
    await page.keyboard.press("Escape");

    await section(page, "Sub-tickets").getByRole("button", { name: new RegExp(`^${child.name}`) }).click();
    await expect(title(page)).toHaveText(child.name);
    await action(page, /^Delete/);
    await expect(sheet(page).getByRole("button", { name: "Cancel" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toHaveCount(0);
    expect(await names()).toContain(child.name);
    await action(page, /^Delete/);
    await sheet(page).getByRole("button", { name: "Delete", exact: true }).click();
    await expect(page.getByText(/ is deleted$/)).toBeVisible();
    await expect(title(page)).toHaveText(ticket.name);
    await expect(section(page, "Sub-tickets")).toContainText("None yet.");
    expect(await names()).not.toContain(child.name);
  },

  /** A Story in Review lists its findings; one opens its file, or is cancelled after a question. */
  async finding(one: PadTicketCase) {
    const { page, request } = one;
    const { module, add, move, stateId } = await board(request);
    const story = await add("Reviewed");
    const finding = await add("Handle an empty answer", {
      type: "Implementation", parent: story.id,
      description: "It fails without rows.\n\nPath: src/rows.ts\nLines: 12-18",
    });
    await move(story, "Implement", "Review");
    await openTicket(one, module, story);
    const findings = section(page, "Review findings");
    await expect(findings).toContainText(finding.name);
    await expect(findings).toContainText("src/rows.ts:12-18");
    await expect(findings).toContainText("1 fix queued");

    await findings.getByRole("button", { name: /^Cancel / }).click();
    await expect(sheet(page).getByRole("button", { name: "Keep it" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toHaveCount(0);
    expect((await getWorkItem(request, finding.id)).state_id).toBe(stateId("Implement"));
    await findings.getByRole("button", { name: /^Cancel / }).click();
    await sheet(page).getByRole("button", { name: "Cancel this finding" }).click();
    await expect(findings).toContainText("Cancelled");
    await expect(findings.getByRole("button", { name: /^Cancel / })).toHaveCount(0);
    expect((await getWorkItem(request, finding.id)).state_id).toBe(stateId("Cancelled"));

    await findings.getByRole("button", { name: /^Open the file of / }).click();
    await expect(page.locator("header.work-head")).toContainText("Changes");
  },
};

/** On the page's invented data: the browser stack has no agents. */
export const padTicketDemoCases = {
  /** What to start, as which model and with which words; a failed start is tried again as the same one. */
  async start(page: Page) {
    await page.setViewportSize(SIDEWAYS);
    await demo(page, "pad-start");
    await expect(sheet(page).getByRole("button", { name: /^Run Implement/ })).toHaveAttribute("aria-pressed", "true");
    await sheet(page).getByRole("button", { name: /^Just chat/ }).click();
    await sheet(page).getByRole("button", { name: "Codex", exact: true }).click();
    await sheet(page).getByRole("combobox", { name: "Model" }).selectOption({ label: "GPT-6 Codex" });
    await sheet(page).getByRole("combobox", { name: "Effort" }).selectOption({ label: "High" });
    await sheet(page).getByRole("textbox", { name: /^Your message/ }).fill("What is left to do?");
    await sheet(page).getByRole("button", { name: "Start GPT-6 Codex" }).click();
    await expect(page.getByRole("navigation", { name: "Parts of TKT-803" }).getByRole("button", { name: "Chat" }))
      .toHaveAttribute("aria-current", "true");
    await expect(page.getByRole("textbox", { name: /^Message Codex/ })).toBeVisible();
  },

  /** Every live agent is a tab; a reply belongs to its chat, also after a look at another one. */
  async severalChats(page: Page) {
    await page.setViewportSize(SIDEWAYS);
    await demo(page, "pad-chats");
    const tabs = page.getByRole("navigation", { name: "Parts of TKT-951" });
    await expect(tabs.getByRole("button")).toHaveText(["Details", "Claude", "Codex?"]);
    await page.getByRole("textbox", { name: /^Message Claude/ }).fill("Only for Claude");
    await tabs.getByRole("button", { name: /^Codex/ }).click();
    await expect(section(page, "Question")).toBeVisible();
    await expect(page.getByText("Only for Claude")).toHaveCount(0);
    await page.setViewportSize(UPRIGHT);
    await expect(tabs.getByRole("button", { name: /^Codex/ })).toHaveAttribute("aria-current", "true");
    await tabs.getByRole("button", { name: /^Claude/ }).click();
    await expect(page.getByRole("textbox", { name: /^Message Claude/ })).toHaveValue("Only for Claude");
  },

  /** What ended is read in the app; a terminal agent goes on, seen by its status alone. */
  async earlier(page: Page) {
    await page.setViewportSize(UPRIGHT);
    await demo(page, "pad-earlier");
    await button(page, /^Read the chat with Claude/).click();
    await expect(page.getByText("41 of 42 lists match.")).toBeVisible();
    await expect(button(page, "Start again…")).toBeVisible();
    await page.getByRole("navigation", { name: "Parts of TKT-803" }).getByRole("button", { name: "Details" }).click();
    await button(page, /^Resume Codex/).click();
    await sheet(page).getByRole("button", { name: "Cancel" }).click();
    await expect(sheet(page)).toHaveCount(0);
    await button(page, /^Resume Codex/).click();
    await sheet(page).getByRole("button", { name: "Resume", exact: true }).click();
    await expect(page.getByRole("status").getByText("Codex goes on")).toBeVisible();
    await expect(page.getByRole("textbox", { name: /^Message/ })).toHaveCount(0);
  },
};
