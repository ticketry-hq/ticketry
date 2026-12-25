import { mkdir, mkdtemp, readFile, rm, unlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { createModule, createWorkItem, getWorkspace, refreshTaskDocuments, selectModuleForProfile } from "./support";
import { callMcpTool } from "./work-items-migration-support";
import { ensureWorkflowFixture } from "./workflow-fixture";

/** A ticket's design folder and attachments on an iPad, over the real phone link and real files. */
export interface PadDocumentsContext {
  readonly projectId: string;
  readonly module: { readonly id: string; readonly name: string };
  readonly storyTypeId: string;
  readonly folder: string;
}

export async function createPadDocumentsContext(request: APIRequestContext): Promise<PadDocumentsContext> {
  const projectId = (await getWorkspace(request)).id;
  const types = (await ensureWorkflowFixture(request, projectId)).issue_types.nodes;
  const module = await createModule(request, projectId, {
    name: `Pad documents ${crypto.randomUUID().slice(0, 8)}`,
    issue_type_id: types.find(({ level }) => level === "module")!.id,
  });
  const folder = await mkdtemp(join(tmpdir(), "ticketry-pad-documents-"));
  await selectModuleForProfile(request, projectId, module.id, folder);
  return { projectId, module, storyTypeId: types.find(({ name }) => name === "Story")!.id, folder };
}

export const removePadDocumentsContext = (context: PadDocumentsContext) =>
  rm(context.folder, { recursive: true, force: true });

interface Opened {
  readonly ticketId: string;
  /** Its design folder on the Mac. */
  readonly folder: string;
  write(path: string, content: string): Promise<void>;
  /** The Mac looks through the folder, as it does when an agent wrote there. */
  notice(): Promise<unknown>;
}

const slug = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, "-");
const tabs = (page: Page) => page.getByRole("navigation", { name: /^Parts of / });
const tab = (page: Page, name: string) => tabs(page).getByRole("button", { name, exact: true });
const attachments = (page: Page) => page.getByRole("region", { name: "Attachments" });

/** A new Story with these files, opened from the left column. */
async function openStory(
  page: Page,
  request: APIRequestContext,
  { context, pair, name, files }: {
    context: PadDocumentsContext;
    pair: (page: Page) => Promise<void>;
    name: string;
    files: Readonly<Record<string, string>>;
  },
): Promise<Opened> {
  const { projectId, module, storyTypeId } = context;
  const ticket = await createWorkItem(request, projectId, {
    name, issue_type_id: storyTypeId, parent_id: module.id,
  });
  const folder = join(
    context.folder, "spec", `${slug(module.name)}--${module.id.slice(0, 8)}`,
    `T${ticket.sequence_id}--${slug(name)}`,
  );
  const write = async (path: string, content: string) => {
    await mkdir(dirname(join(folder, path)), { recursive: true });
    await writeFile(join(folder, path), content, "utf8");
  };
  for (const [path, content] of Object.entries(files)) await write(path, content);
  await pair(page);
  await page.getByRole("navigation", { name: "Modules" }).getByRole("button", { name: module.name, exact: true }).click();
  // Upright, the list slides over the work area and is closed at first.
  const column = page.getByRole("complementary");
  if (!(await column.isVisible())) await page.getByRole("button", { name: "Show the list" }).click();
  await column.getByRole("button").filter({ hasText: name }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(name);
  return {
    ticketId: ticket.id,
    folder,
    write,
    notice: () => refreshTaskDocuments(request, ticket.id, projectId, module.id),
  };
}

const LAMP = {
  "lamp.html": `<!doctype html><meta charset="utf-8"><title>Lamp</title><link rel="stylesheet" href="look/lamp.css">
<h1>Lamp</h1><button>Turn on</button><img src="look/dot.svg" alt="Dot"><ul id="tries"></ul><div style="height:3000px"></div>
<script src="look/lamp.js"></script>`,
  "look/lamp.css": "h1 { color: rgb(1, 2, 3) }",
  "look/dot.svg": `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="20"/></svg>`,
  "look/lamp.js": `
const button = document.querySelector("button");
button.onclick = () => { button.textContent = "On"; };
const tries = {
  "the app's page": () => parent.document.body.innerHTML,
  "its storage": () => parent.localStorage.length,
  "storage of its own": () => localStorage.length,
  "the Mac": async () => {
    const answer = await fetch("/phone-link/graphql", { method: "POST", body: '{"query":"{__typename}"}' });
    if (!answer.ok) throw new Error("refused");
  },
  "a new address for the app": () => { top.location.href = "about:blank"; },
};
for (const [what, attempt] of Object.entries(tries)) {
  Promise.resolve().then(attempt).then(() => "reached", () => "refused").then((how) => {
    const line = document.createElement("li");
    line.textContent = what + ": " + how;
    document.querySelector("#tries").append(line);
  });
}`,
};

type Case = (
  page: Page,
  request: APIRequestContext,
  phone: { context: PadDocumentsContext; pair: (page: Page) => Promise<void> },
) => Promise<void>;

export const padDocumentCases = {
  /** Formatted, at the place it was left, and gone or new by itself. */
  async markdown(page, request, phone) {
    const paragraphs = Array.from({ length: 60 }, (_, at) => `Paragraph ${at + 1} of the plan.`).join("\n\n");
    const story = await openStory(page, request, {
      ...phone, name: "Pad reads a plan",
      files: { "PLAN.md": `# The whole plan\n\n| Part | Days |\n| --- | --- |\n| Base | 3 |\n\n${paragraphs}\n` },
    });
    await page.getByRole("region", { name: "Documents" }).getByRole("button", { name: /PLAN\.md/ }).click();
    await expect(page.getByRole("heading", { name: "The whole plan" })).toBeVisible();
    await expect(page.getByRole("cell", { name: "Base" })).toBeVisible();

    const main = page.getByRole("main");
    await page.getByText("Paragraph 50 of the plan.").scrollIntoViewIfNeeded();
    const place = await main.evaluate((element) => element.scrollTop);
    expect(place).toBeGreaterThan(300);
    await tab(page, "Details").click();
    await tab(page, "PLAN").click();
    await expect.poll(() => main.evaluate((element) => element.scrollTop)).toBe(place);

    await story.write("notes/ideas.md", "# Written by an agent\n");
    await story.notice();
    await tab(page, "ideas").click();
    await expect(page.getByRole("heading", { name: "Written by an agent" })).toBeVisible();
    await story.write("notes/ideas.md", "# Written again\n");
    await story.notice();
    await expect(page.getByRole("heading", { name: "Written again" })).toBeVisible();
    await unlink(join(story.folder, "notes/ideas.md"));
    await story.notice();
    await expect(page.getByText("This document is no longer on your Mac.")).toBeVisible();
    await expect(tab(page, "ideas")).toHaveCount(0);
  },

  /** Runs as on the Mac, reaches nothing, and stays as it was while the person looks elsewhere. */
  async design(page, request, phone) {
    await openStory(page, request, { ...phone, name: "Pad runs a design", files: { ...LAMP, "SPEC.md": "# Lamp spec\n" } });
    const requests: string[] = [];
    page.on("request", (one) => requests.push(one.url()));
    await tab(page, "lamp").click();
    const design = page.frameLocator("iframe[title=lamp]");
    await expect(design.getByRole("heading", { name: "Lamp" })).toHaveCSS("color", "rgb(1, 2, 3)");
    await expect.poll(() => design.getByRole("img", { name: "Dot" })
      .evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(40);
    await design.getByRole("button", { name: "Turn on" }).click();
    await expect(design.getByRole("listitem")).toHaveCount(5);
    for (const line of await design.getByRole("listitem").allTextContents()) expect(line).toMatch(/: refused$/);

    // A frame cannot send the sign-in, so an address must not hold it either.
    const token = await page.evaluate(() =>
      (JSON.parse(localStorage.getItem("ticketry.phone.browser-pairing:v1")!) as { token: string }).token);
    expect(requests.some((url) => url.includes("/look/dot.svg"))).toBe(true);
    expect(requests.filter((url) => url.includes(token))).toEqual([]);

    await design.locator("body").evaluate(() => window.scrollTo(0, 900));
    await tab(page, "SPEC").click();
    await expect(page.getByRole("heading", { name: "Lamp spec" })).toBeVisible();
    await tab(page, "lamp").click();
    await expect(design.getByRole("button", { name: "On" })).toBeAttached();
    expect(await design.locator("body").evaluate(() => window.scrollY)).toBe(900);

    // Beside another app the window is a phone's; the design goes on behind it.
    const wide = page.viewportSize()!;
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(tabs(page)).toHaveCount(0);
    await page.setViewportSize(wide);
    await expect(tab(page, "lamp")).toHaveAttribute("aria-current", "true");
    await expect(design.getByRole("button", { name: "On" })).toBeAttached();
    expect(await design.locator("body").evaluate(() => window.scrollY)).toBe(900);
  },

  /** Saved to the file, and never over words that came meanwhile without asking. */
  async edit(page, request, phone) {
    const story = await openStory(page, request, {
      ...phone, name: "Pad corrects a spec", files: { "SPEC.md": "# First words\n" },
    });
    const onDisk = () => readFile(join(story.folder, "SPEC.md"), "utf8");
    const box = page.getByRole("textbox", { name: "SPEC.md" });
    const edit = async (text: string) => {
      await page.getByRole("button", { name: "Edit", exact: true }).click();
      await box.fill(text);
    };
    const save = () => page.getByRole("button", { name: "Save", exact: true }).click();

    await tab(page, "SPEC").click();
    await edit("# Better words\n");
    await page.getByRole("button", { name: "Preview" }).click();
    await expect(page.getByRole("heading", { name: "Better words" })).toBeVisible();
    await page.getByRole("button", { name: "Write" }).click();
    await save();
    await expect(page.getByRole("button", { name: "Edit", exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Better words" })).toBeVisible();
    expect(await onDisk()).toBe("# Better words\n");

    // The file changes while it is edited here; the person keeps their own.
    await edit("# My words\n");
    await story.write("SPEC.md", "# Words from the Mac\n");
    await save();
    await expect(page.getByText("# Words from the Mac")).toBeVisible();
    expect(await onDisk()).toBe("# Words from the Mac\n");
    await page.getByRole("button", { name: /^Keep mine/ }).click();
    await expect(page.getByRole("heading", { name: "My words" })).toBeVisible();
    expect(await onDisk()).toBe("# My words\n");

    // And once more; this time the Mac's stay.
    await edit("# Never mind\n");
    await story.write("SPEC.md", "# The Mac again\n");
    await save();
    await page.getByRole("button", { name: /^Take the Mac/ }).click();
    await expect(page.getByRole("heading", { name: "The Mac again" })).toBeVisible();
    expect(await onDisk()).toBe("# The Mac again\n");
  },

  /** What the app can show opens in it; the rest is named. Removing asks first. */
  async attachments(page, request, phone) {
    const story = await openStory(page, request, { ...phone, name: "Pad opens attachments", files: {} });
    const { context } = phone;
    const files = {
      "dot.svg": LAMP["look/dot.svg"],
      "notes.txt": "two lamps\n",
      "page.html": "<h1>Attached page</h1>",
      "model.step": "ISO-10303-21;",
    };
    for (const [name, content] of Object.entries(files)) {
      const path = join(context.folder, name);
      await writeFile(path, content, "utf8");
      const result = await callMcpTool<{ success?: boolean }>("attach_file", {
        project_id: context.projectId, task_id: story.ticketId, file_path: path,
      });
      expect(result.success).toBe(true);
    }
    // They were attached while the ticket was open.
    await expect(attachments(page).getByRole("listitem")).toHaveCount(4);
    const open = (name: string) => attachments(page).getByRole("button", { name: new RegExp(`^${name}`) }).click();
    const dialog = (name: string) => page.getByRole("dialog", { name });

    await open("dot.svg");
    await expect.poll(() => dialog("dot.svg").getByRole("img")
      .evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(40);
    await page.keyboard.press("Escape");
    await open("notes.txt");
    await expect(dialog("notes.txt")).toContainText("two lamps");
    await dialog("notes.txt").getByRole("button", { name: "Close" }).click();
    await open("page.html");
    await expect(page.frameLocator('iframe[title="page.html"]').getByRole("heading")).toHaveText("Attached page");
    await dialog("page.html").getByRole("button", { name: "Close" }).click();
    await expect(attachments(page)).toContainText("Opens only on your Mac");
    await expect(attachments(page).getByRole("button", { name: /^model\.step/ })).toHaveCount(0);

    await attachments(page).getByRole("button", { name: "Remove dot.svg…" }).click();
    await page.getByRole("button", { name: "Keep it" }).click();
    await expect(attachments(page).getByRole("listitem")).toHaveCount(4);
    await attachments(page).getByRole("button", { name: "Remove dot.svg…" }).click();
    await page.getByRole("button", { name: "Remove attachment" }).click();
    await expect(attachments(page).getByRole("listitem")).toHaveCount(3);
    await expect(attachments(page)).not.toContainText("dot.svg");
  },

  /** With no Mac: what is open stays, the rest says what it needs. */
  async offline(page) {
    await page.goto("/phone.html?demo=document-offline");
    await expect(page.getByText(/It needs your Mac, which is not connected now\./)).toBeVisible();
    await expect(page.getByRole("button", { name: "Edit", exact: true })).toBeDisabled();
    await page.goto("/phone.html?demo=documents-away");
    await expect(page.getByRole("button", { name: "Remove sketch.svg…" })).toBeDisabled();
    await tab(page, "SPEC").click();
    await expect(page.getByRole("heading", { name: "How servings are rounded", exact: true })).toBeVisible();
  },
} satisfies Record<string, Case>;
