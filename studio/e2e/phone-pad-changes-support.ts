import { readFile, realpath, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, type APIRequestContext, type Page } from "@playwright/test";
import { getWorkItems } from "./support";
import {
  commitFile, createRepository, createWorktree, discardWorktrees, exists, git, removeRepository, worktreeFixture,
  worktreeStatus,
} from "./worktrees-and-changes-support";

/**
 * Changes and Git on an iPad, over the real phone link and disposable
 * repositories. Pull requests, slow answers and missing ones are in the unit
 * tests: they need GitHub or a Mac that keeps silent.
 */
interface PadChangesCase {
  readonly page: Page;
  readonly request: APIRequestContext;
  readonly pair: (page: Page) => Promise<void>;
}

interface Checkout {
  readonly projectId: string;
  readonly story: { readonly id: string; readonly name: string };
  /** The module's own folder, on main. */
  readonly folder: string;
  /** The Story's worktree, or empty while it has none. */
  readonly worktree: string;
}

const column = (page: Page) => page.getByRole("complementary");
const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const files = (page: Page) => page.getByRole("list", { name: "Changed files" }).getByRole("button");
const diff = (page: Page, path: string) => page.getByRole("region", { name: `Changes in ${path}` });
const told = (page: Page) => page.getByRole("status", { name: "Git on your Mac" });
const sheet = (page: Page) => page.getByRole("dialog", { name: "Merge", exact: true });
const mergeButton = (page: Page) => sheet(page).getByRole("button", { name: "Merge into main" });
const conflict = (page: Page) => page.getByRole("region", { name: "Merge conflict" });
const head = async (folder: string, of = "main") => (await git(folder, "rev-parse", of)).trim();

/** A module on its own repository with one Story, opened in the iPad's Details. */
async function withStory(
  { page, request, pair }: PadChangesCase,
  { committed }: { committed: Readonly<Record<string, string>> | null },
  run: (checkout: Checkout) => Promise<void>,
): Promise<void> {
  const fixture = await worktreeFixture(request);
  const id = crypto.randomUUID().slice(0, 8);
  const folder = await createRepository("pad-changes");
  const module = await fixture.module(`Pad changes ${id}`, folder);
  const story = await fixture.story(`Pad change ${id}`, module.id);
  try {
    let worktree = "";
    if (committed) {
      await createWorktree(request, story.id);
      worktree = (await worktreeStatus(request, story.id)).path!;
      for (const [path, text] of Object.entries(committed)) await commitFile(worktree, path, text, `Write ${path}`);
    }
    await pair(page);
    await page.getByRole("navigation", { name: "Modules" }).getByRole("button", { name: module.name, exact: true }).click();
    await column(page).getByRole("button").filter({ hasText: story.name }).click();
    await expect(heading(page)).toHaveText(story.name);
    await run({ projectId: fixture.projectId, story, folder, worktree });
  } finally {
    await discardWorktrees(request, [story.id]);
    await removeRepository(folder);
  }
}

/**
 * Lets a case take the Mac away while the page stays open. Refusing new calls
 * is not enough, and neither is the browser's offline mode: both leave the
 * live stream open.
 */
async function awayMac(page: Page) {
  await page.addInitScript(() => {
    const cut = new AbortController();
    Object.assign(window, { cutLiveStream: () => cut.abort() });
    const real = window.fetch;
    window.fetch = (input, init) => {
      const live = new Headers(init?.headers).get("accept") === "text/event-stream" && !cut.signal.aborted;
      return real(input, live ? { ...init, signal: AbortSignal.any([cut.signal, ...(init?.signal ? [init.signal] : [])]) } : init);
    };
  });
  const link = "**/phone-link/**";
  return {
    async leave() {
      await page.route(link, (route) => route.abort());
      await page.evaluate(() => (window as unknown as { cutLiveStream: () => void }).cutLiveStream());
    },
    comeBack: () => page.unroute(link),
  };
}

/** From Details to a merge that is ready to confirm. */
async function openMerge(page: Page, { folder, worktree }: Checkout): Promise<void> {
  await button(page, "See changes").click();
  await button(page, "Merge…").click();
  await expect(sheet(page).getByRole("button", { name: "Cancel" })).toBeFocused();
  for (const fact of [
    (await git(worktree, "branch", "--show-current")).trim(),
    (await head(worktree, "HEAD")).slice(0, 7),
    (await head(folder)).slice(0, 7),
  ]) await expect(sheet(page)).toContainText(fact);
  await expect(mergeButton(page)).toBeEnabled();
}

async function stopAtConflict(page: Page, checkout: Checkout): Promise<void> {
  await commitFile(checkout.folder, "README.md", "Written on main\n", "Change on main");
  await openMerge(page, checkout);
  await mergeButton(page).click();
  await expect(conflict(page).getByRole("listitem")).toHaveText(["README.md"]);
  await expect(told(page)).toContainText("The merge stopped at a conflict.");
  // Finished reading: the Mac calls a merge aborted when it looks in the middle of a commit.
  await expect(button(page, "Check the files again")).toBeEnabled();
  await expect(conflict(page).getByRole("button", { name: "Finish merge…" })).toBeDisabled();
}

async function settle(page: Page, action: "Finish merge" | "Abort merge"): Promise<void> {
  await conflict(page).getByRole("button", { name: `${action}…` }).click();
  await expect(page.getByRole("dialog").getByRole("button", { name: "Cancel" })).toBeFocused();
  await page.getByRole("dialog").getByRole("button", { name: action }).click();
  await expect(conflict(page)).toHaveCount(0);
}

export const padChangesCases = {
  /** A new worktree has nothing in it, and a discard takes its folder away. */
  worktree: (phone: PadChangesCase) => withStory(phone, { committed: null }, async ({ story }) => {
    const { page, request } = phone;
    await button(page, "Create worktree…").click();
    await expect(page.getByRole("dialog")).toContainText("Do you trust that folder?");
    await page.getByRole("dialog").getByRole("button", { name: "Trust and create" }).click();
    await expect(told(page)).toContainText("The worktree is ready.");
    const { path } = await worktreeStatus(request, story.id);
    expect(await exists(path!)).toBe(true);
    // The yes to the question reached the agent's own settings, for this folder.
    const settings = await readFile(join(process.env.CODEX_HOME!, "config.toml"), "utf8");
    expect(settings).toContain(await realpath(path!));

    await button(page, "Discard…").click();
    await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
    expect(await exists(path!)).toBe(true);
    // An agent commits while the question is open: nothing goes that was not named.
    await button(page, "Discard…").click();
    const question = page.getByRole("dialog");
    await expect(question.getByRole("button", { name: "Discard worktree" })).toBeEnabled();
    await commitFile(path!, "soup.md", "Leek soup\n", "Write meanwhile");
    await question.getByRole("button", { name: "Discard worktree" }).click();
    await expect(question.getByRole("alert")).toContainText("Nothing was discarded.");
    await expect(question).toContainText("1 commit that is not in main will be lost.");
    expect(await exists(path!)).toBe(true);
    await question.getByRole("button", { name: "Discard worktree" }).click();
    await expect(told(page)).toContainText("The worktree is gone.");
    expect(await exists(path!)).toBe(false);
    await expect(button(page, "Create worktree…")).toBeVisible();
  }),

  /** From the module's folder to the Story's worktree, one file at a time, then a commit. */
  review: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "soup.md": "Leek soup\n" } }, async ({ story, folder, worktree }) => {
      const { page } = phone;
      await writeFile(join(folder, "README.md"), "Changed in the module's folder\n");
      await writeFile(join(worktree, "bread.md"), "Rye bread\n");
      await writeFile(join(worktree, "photo.bin"), Buffer.from([0, 9, 8, 0, 254]));

      await column(page).getByRole("button", { name: /^Changes/ }).click();
      await expect(heading(page)).toContainText("its own folder");
      await expect(files(page)).toHaveCount(1);
      await expect(diff(page, "README.md")).toContainText("Changed in the module's folder");
      await button(page, "Other checkout").click();
      await page.getByRole("dialog").getByRole("button").filter({ hasText: story.name }).click();
      await expect(heading(page)).toHaveText(story.name);
      await expect(files(page)).toHaveCount(3);

      await files(page).filter({ hasText: "soup.md" }).click();
      await expect(diff(page, "soup.md")).toContainText("Leek soup");
      // As many lines as before, so only Refresh can tell that the words are others.
      await writeFile(join(worktree, "soup.md"), "Onion soup\n");
      await button(page, "Refresh").click();
      await expect(diff(page, "soup.md")).toContainText("Onion soup");
      await button(page, "Raw patch").click();
      await expect(diff(page, "soup.md")).toContainText("+++ b/soup.md");
      await files(page).filter({ hasText: "photo.bin" }).click();
      await expect(diff(page, "photo.bin")).toContainText("This is not a text file, so only the raw patch is shown.");

      const before = await head(worktree, "HEAD");
      await expect(button(page, "Merge…")).toBeDisabled();
      await button(page, "Commit").click();
      await expect(told(page)).toContainText("Committed.");
      expect((await git(worktree, "rev-list", "--count", `${before}..HEAD`)).trim()).toBe("1");
      expect(await git(worktree, "status", "--porcelain")).toBe("");
      expect(await git(folder, "status", "--porcelain")).toContain("README.md");
      await expect(button(page, "Commit")).toHaveCount(0);
    }),

  /** Cancel merges nothing; the confirmed merge moves main once and no ticket. */
  merge: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "soup.md": "Leek soup\n" } }, async (checkout) => {
      const { page, request } = phone;
      const { folder, worktree, story, projectId } = checkout;
      const state = async () => (await getWorkItems(request, projectId)).find(({ id }) => id === story.id)!.state_id;
      const [before, from] = [await head(folder), await state()];
      await openMerge(page, checkout);
      await sheet(page).getByRole("button", { name: "Cancel" }).click();
      await expect(button(page, "Merge…")).toBeFocused();
      expect(await head(folder)).toBe(before);

      await button(page, "Merge…").click();
      await mergeButton(page).click();
      await expect(told(page)).toContainText("Merged into main. The ticket stays where it is.");
      await expect(page.getByText("Everything here is already in main.")).toBeVisible();
      await expect(button(page, "Merge…")).toHaveCount(0);
      const moves = (await git(folder, "reflog", "show", "main", "--format=%H")).trim().split("\n");
      expect(moves.indexOf(before)).toBe(1);
      await git(folder, "merge-base", "--is-ancestor", await head(worktree, "HEAD"), "main");
      expect(await exists(join(folder, "soup.md"))).toBe(true);
      expect(await state()).toBe(from);
    }),

  /** The Mac refuses what is not on the screen any more, and the person looks again. */
  outOfDate: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "soup.md": "Leek soup\n" } }, async (checkout) => {
      const { page } = phone;
      await openMerge(page, checkout);
      await commitFile(checkout.folder, "salt.md", "Salt\n", "Meanwhile on main");
      const meanwhile = await head(checkout.folder);
      await mergeButton(page).click();
      await expect(sheet(page).getByRole("alert")).toContainText("Nothing was merged. The branches changed after you looked");
      await expect(sheet(page)).toContainText(meanwhile.slice(0, 7));
      await expect(mergeButton(page)).toBeEnabled();
      expect(await head(checkout.folder)).toBe(meanwhile);
      await mergeButton(page).click();
      await expect(told(page)).toContainText("Merged into main.");
      expect(await exists(join(checkout.folder, "soup.md"))).toBe(true);
    }),

  conflictFinished: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "README.md": "Written in the worktree\n" } }, async (checkout) => {
      const { page } = phone;
      const { folder, worktree } = checkout;
      await stopAtConflict(page, checkout);
      await writeFile(join(folder, "README.md"), "Written in both\n");
      await git(folder, "add", "README.md");
      await button(page, "Check the files again").click();
      await expect(conflict(page).getByRole("heading")).toHaveText("The conflict is resolved");
      await settle(page, "Finish merge");
      await expect(told(page)).toContainText("The merge is finished.");
      await git(folder, "merge-base", "--is-ancestor", await head(worktree, "HEAD"), "main");
      expect(await git(folder, "show", "main:README.md")).toBe("Written in both\n");
    }),

  conflictSettledElsewhere: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "README.md": "Written in the worktree\n" } }, async (checkout) => {
      const { page } = phone;
      const { folder, worktree } = checkout;
      await stopAtConflict(page, checkout);
      await conflict(page).getByRole("button", { name: "Abort merge…" }).click();
      await expect(page.getByRole("dialog").getByRole("button", { name: "Cancel" })).toBeFocused();
      await writeFile(join(folder, "README.md"), "Resolved on the Mac\n");
      await git(folder, "add", "README.md");
      await git(folder, "commit", "--no-edit");
      const merged = await head(folder);
      await page.getByRole("dialog").getByRole("button", { name: "Abort merge" }).click();
      await expect(told(page)).toContainText("The merge already finished.");
      await expect(conflict(page)).toHaveCount(0);
      expect(await head(folder)).toBe(merged);
      await git(folder, "merge-base", "--is-ancestor", await head(worktree, "HEAD"), "main");
    }),

  conflictAborted: (phone: PadChangesCase) =>
    withStory(phone, { committed: { "README.md": "Written in the worktree\n" } }, async (checkout) => {
      const { page } = phone;
      await stopAtConflict(page, checkout);
      const before = await head(checkout.folder);
      await settle(page, "Abort merge");
      await expect(told(page)).toContainText("The merge was aborted.");
      expect(await head(checkout.folder)).toBe(before);
      expect(await git(checkout.folder, "status", "--porcelain")).toBe("");
    }),

  /** What was on the screen before the Mac went away is never merged after it is back. */
  offline: async (phone: PadChangesCase) => {
    const mac = await awayMac(phone.page);
    await withStory(phone, { committed: { "soup.md": "Leek soup\n" } }, async (checkout) => {
      const { page } = phone;
      await openMerge(page, checkout);
      await mac.leave();
      await expect(page.getByText(/^Mac offline\. Read only, from /)).toBeVisible({ timeout: 30_000 });
      await expect(mergeButton(page)).toBeDisabled();
      await commitFile(checkout.folder, "salt.md", "Salt\n", "Meanwhile on main");
      const meanwhile = await head(checkout.folder);

      // Back again, with the new preview still under way.
      let answer = () => {};
      const held = new Promise<void>((resolve) => { answer = resolve; });
      await mac.comeBack();
      await page.route("**/phone-link/graphql", async (route) => {
        if (route.request().postDataJSON()?.operationName === "WorktreeMergePreview") await held;
        await route.fallback();
      });
      await expect(page.getByText(/^Mac offline/)).toHaveCount(0, { timeout: 25_000 });
      await expect(sheet(page)).toContainText("Reading the branches…");
      await expect(mergeButton(page)).toBeDisabled();
      answer();
      await expect(sheet(page)).toContainText(meanwhile.slice(0, 7));
      await expect(sheet(page).getByRole("alert")).toContainText("This changed while you were looking.");
      await expect(mergeButton(page)).toBeEnabled();
      expect(await head(checkout.folder)).toBe(meanwhile);
    });
  },
};
