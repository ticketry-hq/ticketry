import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { createModule, createWorkItem, getWorkItems, getWorkspace } from "./support";
import { ensureWorkflowFixture } from "./workflow-fixture";

/** The iPad's layouts: which modules are open, the list, Now, and one place in every width. */
export interface PadBoardContext {
  readonly projectId: string;
  readonly storyTypeId: string;
  readonly module: { readonly id: string; readonly name: string };
  readonly other: { readonly id: string; readonly name: string };
  readonly ticket: { readonly id: string; readonly name: string };
}

export async function createPadBoardContext(request: APIRequestContext): Promise<PadBoardContext> {
  const projectId = (await getWorkspace(request)).id;
  const types = (await ensureWorkflowFixture(request, projectId)).issue_types.nodes;
  const storyTypeId = types.find(({ name }) => name === "Story")!.id;
  const id = crypto.randomUUID().slice(0, 8);
  const newModule = (name: string) =>
    createModule(request, projectId, { name: `${name} ${id}`, issue_type_id: types.find(({ level }) => level === "module")!.id });
  const module = await newModule("Pad first");
  const other = await newModule("Pad second");
  const ticket = await createWorkItem(request, projectId, {
    name: "Pad ticket left open", issue_type_id: storyTypeId, parent_id: module.id,
  });
  await createWorkItem(request, projectId, {
    name: "Pad sub-ticket", issue_type_id: storyTypeId, parent_id: ticket.id,
  });
  return { projectId, storyTypeId, module, other, ticket };
}

const SIDEWAYS = { width: 1194, height: 834 };
const UPRIGHT = { width: 834, height: 1194 };
const BESIDE = { width: 390, height: 844 };

const strip = (page: Page) => page.getByRole("navigation", { name: "Modules" });
export const padTab = (page: Page, name: string) => strip(page).getByRole("button", { name, exact: true });
export const padColumn = (page: Page) => page.getByRole("complementary");
const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const row = (page: Page, name: string) => padColumn(page).getByRole("button").filter({ hasText: name });
const closeButtons = (page: Page) => strip(page).getByRole("button", { name: /^Close / });
const modulesMenu = (page: Page) => page.getByRole("dialog", { name: "Modules" });
const demo = (page: Page, scenario: string) => page.goto(`/phone.html?demo=${scenario}`);

/** The module tabs of the Mac's own window. */
async function tabsOnTheMac(page: Page): Promise<string[]> {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  const tabs = page.getByRole("tablist", { name: "Project module tabs" }).locator('[role="tab"][data-module-id]');
  await expect(tabs.first()).toBeVisible();
  return tabs.allTextContents();
}

type LinkCase = (page: Page, pad: PadBoardContext & { pair: (page: Page) => Promise<void> }, request: APIRequestContext) => Promise<void>;

/** Over the phone link and the Mac's real board. */
export const padShellLinkCases = {
  /** Opened and closed here only: the Mac's own window keeps its tabs. */
  async modules(page, { pair, module, other, ticket }) {
    const before = await tabsOnTheMac(page);
    expect(before.join()).toContain(module.name);
    await page.setViewportSize(SIDEWAYS);
    await pair(page);
    await padTab(page, module.name).click();
    await row(page, ticket.name).click();
    await expect(heading(page)).toHaveText(ticket.name);

    await page.getByRole("button", { name: `Close ${module.name}` }).click();
    await expect(padTab(page, module.name)).toHaveCount(0);
    await page.getByRole("button", { name: "Undo" }).click();
    await expect(heading(page)).toHaveText(ticket.name);
    await expect(padTab(page, module.name)).toHaveAttribute("aria-current", "true");

    while (await closeButtons(page).count()) {
      const name = await closeButtons(page).getAttribute("aria-label");
      await closeButtons(page).click();
      await expect(page.getByRole("button", { name: name!, exact: true })).toHaveCount(0);
    }
    await expect(heading(page)).toHaveText("No modules open");
    await page.reload();
    await expect(heading(page)).toHaveText("No modules open");

    await page.getByRole("button", { name: "Open a module" }).click();
    await modulesMenu(page).getByRole("textbox", { name: "Find a module" }).fill(other.name);
    await page.keyboard.press("Enter");
    await expect(padTab(page, other.name)).toHaveAttribute("aria-current", "true");
    await page.reload();
    await expect(padTab(page, other.name)).toHaveAttribute("aria-current", "true");
    await expect(strip(page).getByRole("button")).toHaveCount(2);

    expect(await tabsOnTheMac(page)).toEqual(before);
  },

  /** One place in every width, and after a restart. */
  async place(page, { pair, module, ticket }) {
    await page.setViewportSize(SIDEWAYS);
    await pair(page);
    await padTab(page, module.name).click();
    await row(page, ticket.name).click();
    await expect(padColumn(page)).toBeVisible();
    await page.setViewportSize(UPRIGHT);
    await expect(padColumn(page)).toHaveCount(0);
    await expect(heading(page)).toHaveText(ticket.name);
    await page.setViewportSize(BESIDE);
    await expect(page.getByRole("heading", { name: ticket.name })).toBeVisible();
    await expect(page.getByRole("button", { name: "Show the list" })).toHaveCount(0);
    await page.setViewportSize(SIDEWAYS);
    await expect(heading(page)).toHaveText(ticket.name);
    await expect(padColumn(page)).toBeVisible();

    // What was found while narrow stays when it widens, and Back leaves it.
    await page.setViewportSize(BESIDE);
    await page.getByRole("button", { name: "Back", exact: true }).click();
    await page.getByRole("button", { name: "Add or search" }).click();
    await page.getByRole("button", { name: "Search tickets" }).click();
    await page.getByRole("textbox", { name: "Search all tickets" }).fill(ticket.name);
    await page.getByRole("button").filter({ hasText: ticket.name }).first().click();
    await page.setViewportSize(SIDEWAYS);
    await expect(heading(page)).toHaveText(ticket.name);
    await page.getByRole("button", { name: "Back to Search" }).click();
    await expect(heading(page)).toHaveText(module.name);
    await expect(page.getByRole("textbox", { name: `Search ${module.name}` })).toHaveValue(ticket.name);
    await row(page, ticket.name).click();
    await expect(heading(page)).toHaveText(ticket.name);

    // The app starts again: nothing is in the page's own history then.
    await page.evaluate(() => history.replaceState(null, ""));
    await page.reload();
    await expect(heading(page)).toHaveText(ticket.name);
    await expect(padTab(page, module.name)).toHaveAttribute("aria-current", "true");
  },

  async list(page, { pair, module, ticket, projectId }, request) {
    await page.setViewportSize(SIDEWAYS);
    await pair(page);
    await padTab(page, module.name).click();
    await page.getByRole("textbox", { name: "Capture an idea" }).fill("Pad captured idea");
    await page.keyboard.press("Enter");
    await expect(heading(page)).toHaveText("Pad captured idea");
    await expect(row(page, "Pad captured idea")).toBeVisible();
    const saved = (await getWorkItems(request, projectId)).filter(({ name }) => name === "Pad captured idea");
    expect(saved).toHaveLength(1);

    await page.getByRole("button", { name: /^Sub-tickets of / }).click();
    await row(page, "Pad sub-ticket").click();
    await expect(heading(page)).toHaveText("Pad sub-ticket");

    await page.keyboard.press("Meta+f");
    const search = page.getByRole("textbox", { name: `Search ${module.name}` });
    await expect(search).toBeFocused();
    await search.fill("left open");
    await expect(row(page, ticket.name)).toBeVisible();
    await expect(row(page, "Pad captured idea")).toHaveCount(0);
    await search.fill("qqxxzzv");
    await expect(padColumn(page)).toContainText("No tickets match “qqxxzzv”.");
    await page.keyboard.press("Escape");
    await expect(search).toHaveCount(0);

    const fold = page.getByRole("region", { name: "Ideas", exact: true }).getByRole("button", { name: /^Ideas/ });
    await fold.click();
    await expect(row(page, ticket.name)).toHaveCount(0);
    await page.reload();
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await page.getByRole("button", { name: "Hide the list" }).click();
    await page.reload();
    await expect(page.getByRole("button", { name: "Show the list" })).toBeVisible();
    await expect(padColumn(page)).toHaveCount(0);
  },

  async offline(page, { pair, module, ticket }) {
    await page.setViewportSize(SIDEWAYS);
    await pair(page);
    await padTab(page, module.name).click();
    await expect(row(page, ticket.name)).toBeVisible();
    await page.route("**/phone-link/**", (route) => route.abort());
    await page.reload();
    await expect(page.getByText(/^Mac offline\. Read only, from /)).toBeVisible();
    const idea = page.getByRole("textbox", { name: "Capture an idea" });
    await idea.fill("Pad idea without a Mac");
    await expect(page.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
    await expect(page.getByRole("button", { name: "New conversation" })).toBeDisabled();
    await row(page, ticket.name).click();
    await expect(heading(page)).toHaveText(ticket.name);
    await expect(page.getByRole("button", { name: "Move from Ideas" })).toBeDisabled();

    await page.unroute("**/phone-link/**");
    await expect(page.getByText(/^Mac offline/)).toHaveCount(0, { timeout: 25_000 });
    await expect(idea).toHaveValue("Pad idea without a Mac");
    await expect(page.getByRole("button", { name: "Save", exact: true })).toBeEnabled();
  },
} satisfies Record<string, LinkCase>;

/** On the page's invented data, where agents wait. */
export const padShellDemoCases = {
  /** Several answers are one visit: the way back stays the ticket it began at. */
  async now(page: Page): Promise<void> {
    await page.setViewportSize(SIDEWAYS);
    await demo(page, "usual");
    await row(page, "Suggest a dinner from leftovers").click();
    await expect(heading(page)).toHaveText("Suggest a dinner from leftovers");
    await page.getByRole("button", { name: "Now, 2 waiting for you" }).click();
    await expect(heading(page)).toHaveText("Add a searchable cookbook picker");
    await page.getByRole("region", { name: "Question" }).getByRole("button", { name: /^An empty message/ }).click();
    await page.getByRole("button", { name: /^Next: / }).click();
    await expect(heading(page)).toHaveText("Check photos load on a slow network");
    await page.getByRole("button", { name: "Allow once" }).click();
    await expect(page.getByRole("region", { name: "Permission" })).toHaveCount(0);
    await page.getByRole("button", { name: "Back to Suggest a dinner from leftovers" }).click();
    await expect(heading(page)).toHaveText("Suggest a dinner from leftovers");
    await expect(page.getByRole("complementary", { name: "Recipes" })).toBeVisible();
  },

  /** A folded state still says who waits inside. */
  async foldedWaiting(page: Page): Promise<void> {
    await page.setViewportSize(SIDEWAYS);
    await demo(page, "usual");
    const review = page.getByRole("region", { name: "Review" });
    await expect(review.getByLabel("1 waiting for you")).toHaveCount(0);
    await review.getByRole("button", { name: /^Review/ }).click();
    await expect(row(page, "Add a searchable cookbook picker")).toHaveCount(0);
    await expect(review.getByLabel("1 waiting for you")).toBeVisible();
  },

  /** Upright, the list is a layer: Escape and a choice close it, and focus goes back to its button. */
  async slidingList(page: Page): Promise<void> {
    await page.setViewportSize(UPRIGHT);
    await demo(page, "usual");
    const show = page.getByRole("button", { name: "Show the list" });
    await show.click();
    await row(page, "Suggest a dinner from leftovers").click();
    await expect(padColumn(page)).toHaveCount(0);
    await expect(heading(page)).toHaveText("Suggest a dinner from leftovers");
    await expect(show).toBeFocused();
    await page.keyboard.press("Enter");
    await page.getByRole("button", { name: "New conversation" }).click();
    await expect(page.getByRole("textbox", { name: "First message" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "New conversation" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(padColumn(page)).toHaveCount(0);
    await expect(show).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(heading(page)).toHaveText("Recipes");
  },
};
