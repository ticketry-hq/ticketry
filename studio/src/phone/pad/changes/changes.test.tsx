import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS, UPRIGHT } from "../../demo/windowWidth";
import { demoGitOf } from "../demo/changes/demoChangesData";
import { drawDiffsInTests } from "../demo/changes/drawDiffsInTests";
import type { ChangesSituation } from "../demo/changes/demoCheckouts";

const story = "t-949";
const review = { screen: "changes", moduleId: "re", ticketId: story } as const;

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
  drawDiffsInTests();
});
afterEach(() => vi.unstubAllGlobals());

function open(situation: ChangesSituation, at: Parameters<typeof renderDemoPhone>[0] = review) {
  const { mac } = renderDemoPhone(at, (demo) => { demo.situation.changes = situation; });
  return { mac, git: demoGitOf(mac) };
}
const named = (name: string | RegExp) => screen.findByRole("button", { name });
const ready = async (name: string | RegExp) => {
  const found = await named(name);
  await waitFor(() => expect(found).toBeEnabled());
  return found;
};
const dialog = () => within(screen.getByRole("dialog"));
const status = () => screen.getByRole("status", { name: "Git on your Mac" });
const files = () => within(screen.getByRole("list", { name: "Changed files" })).getAllByRole("button");
const setConnection = (mac: DemoMac, state: "offline" | "live") =>
  act(() => mac.change({ connection: state === "live" ? { state } : { state, since: new Date().toISOString() } }));

describe("reading changes", () => {
  it("lists files with their folders and counts, and shows one diff at a time", async () => {
    open("ready");
    await named(/CookbookPicker/);
    expect(files().map((one) => one.getAttribute("aria-label"))).toEqual([
      "src/cookbooks/CookbookPicker.tsx, modified, 9 added, 2 removed",
      "src/cookbooks/searchCookbooks.ts, added, 8 added, 0 removed",
      "docs/cookbooks.md, modified, 1 added, 2 removed",
    ]);
    tap(files()[2]);
    expect(await screen.findByRole("region", { name: "Changes in docs/cookbooks.md" })).toBeVisible();
    expect(screen.queryByRole("region", { name: /CookbookPicker/ })).toBeNull();
    tap(button("Raw patch"));
    expect(within(screen.getByRole("main")).getByText("+++ b/docs/cookbooks.md")).toBeVisible();
    expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  });

  it("shows only the raw patch of what cannot be read as a diff", async () => {
    open("odd-files");
    expect(await screen.findByText(/not a text file, so only the raw patch/)).toBeVisible();
    expect(screen.getByText(/Binary files/)).toBeVisible();
    expect(button("Raw patch")).toBeDisabled();
    tap(button(/recipes\.json/));
    expect(await screen.findByText(/This is the first part, as a raw patch/)).toBeVisible();
  });

  it("folds the list into a button where room is short", async () => {
    setWindowWidth(UPRIGHT);
    open("ready");
    const fold = await named(/3 changed files/);
    expect(fold).toHaveAttribute("aria-expanded", "false");
    tap(fold);
    tap(files()[1]);
    expect(await screen.findByRole("region", { name: "Changes in src/cookbooks/searchCookbooks.ts" })).toBeVisible();
    expect(screen.queryByRole("list", { name: "Changed files" })).toBeNull();
  });

  it("opens the file a finding names, also when it has not changed", async () => {
    open("ready", { ...review, file: "docs/cookbooks.md" });
    expect(await screen.findByRole("region", { name: "Changes in docs/cookbooks.md" })).toBeVisible();
    expect(files()[2]).toHaveAttribute("aria-current", "true");
  });

  it("switches between the worktree and the module's own folder", async () => {
    open("ready", { screen: "home", moduleId: "re" });
    tap(await named(/^Changes/));
    expect(await screen.findByRole("heading", { name: "Recipes, its own folder" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Merge…" })).toBeNull();
    tap(button("Other checkout"));
    await screen.findByRole("dialog");
    tap(await dialog().findByRole("button", { name: /TKT-949/ }));
    expect(await screen.findByRole("heading", { name: "Add a searchable cookbook picker" })).toBeVisible();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("says why nothing can be read, and tries again", async () => {
    const { mac } = open("unreadable");
    expect(await screen.findByText(/The changes did not load\. Your Mac did not answer\./)).toBeVisible();
    mac.situation.changes = "ready";
    tap(within(screen.getByRole("main")).getByRole("button", { name: "Try again" }));
    await named(/CookbookPicker/);
  });
});

describe("Git actions", () => {
  it("offers what the Mac allows, with its reason for the rest", async () => {
    const { git } = open("uncommitted");
    expect(await screen.findByText(/Not ready to merge: Commit or discard/)).toBeVisible();
    expect(button("Merge…")).toBeDisabled();
    tap(button("Commit"));
    expect(status()).toHaveTextContent("Committing.");
    expect(button("Push…")).toBeDisabled();
    await waitFor(() => expect(status()).toHaveTextContent("Committed."));
    expect(screen.queryByRole("button", { name: "Commit" })).toBeNull();
    expect(git.asked.map(({ request }) => request.action)).toEqual(["commit"]);
    await ready("Merge…");
  });

  it("asks before a push, with Cancel in focus", async () => {
    const { git } = open("ready");
    tap(await ready("Push…"));
    expect(await dialog().findByText(/They go to the branch wt\/TKT-949/)).toBeVisible();
    expect(dialog().getByRole("button", { name: "Cancel" })).toHaveFocus();
    tap(dialog().getByRole("button", { name: "Cancel" }));
    expect(git.asked).toEqual([]);
    tap(button("Push…"));
    tap(await dialog().findByRole("button", { name: "Push" }));
    await waitFor(() => expect(status()).toHaveTextContent("Pushed."));
  });

  it("says where a pull request goes and what stays out of it", async () => {
    open("uncommitted");
    tap(await ready("Pull request…"));
    expect(await dialog().findByText(/into main, on GitHub/)).toBeVisible();
    expect(dialog().getByText("Changes that are not committed stay out of it.")).toBeVisible();
    tap(dialog().getByRole("button", { name: "Open pull request" }));
    await waitFor(() => expect(status()).toHaveTextContent("https://example.com/pull/14"));
  });

  it("keeps the Mac's own words when it says no", async () => {
    open("push-refused");
    tap(await ready("Push…"));
    tap(await dialog().findByRole("button", { name: "Push" }));
    await waitFor(() => expect(status()).toHaveTextContent("Your Mac did not push. The remote branch has commits this one does not."));
    expect(within(status()).queryByRole("button", { name: "Retry" })).toBeNull();
    tap(within(status()).getByRole("button", { name: "OK" }));
    expect(status()).toBeEmptyDOMElement();
  });

  it("checks what happened when no answer comes, and repeats the same work", async () => {
    const { git } = open("silent-not-done");
    tap(await ready("Push…"));
    tap(await dialog().findByRole("button", { name: "Push" }));
    await waitFor(() => expect(status()).toHaveTextContent("Your Mac did not push yet. It may still be working on it."));
    expect(status()).not.toHaveTextContent("failed");
    tap(within(status()).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(status()).toHaveTextContent("Pushed."));
    expect(git.asked[1].operationId).toBe(git.asked[0].operationId);
  });

  it("finds that work without an answer was done after all", async () => {
    const { git } = open("silent-done");
    tap(await ready("Push…"));
    tap(await dialog().findByRole("button", { name: "Push" }));
    await waitFor(() => expect(status()).toHaveTextContent("Pushed."));
    expect(git.asked).toHaveLength(1);
  });

  it("are all locked while the Mac is away, and what is loaded stays", async () => {
    const { mac } = open("ready");
    await ready("Merge…");
    setConnection(mac, "offline");
    for (const name of ["Push…", "Pull request…", "Merge…", "Refresh"]) expect(button(name)).toBeDisabled();
    expect(files()).toHaveLength(3);
  });
});

describe("the worktree in Details", () => {
  const details = { screen: "ticket", ticketId: story } as const;
  const section = async () => within(await screen.findByRole("region", { name: "Worktree" }));

  it("leads to its changes and back", async () => {
    open("ready", details);
    expect(await (await section()).findByText("4 commits ahead of main")).toBeVisible();
    tap((await section()).getByRole("button", { name: "See changes" }));
    await named(/CookbookPicker/);
    tap(button("Back to Add a searchable cookbook picker"));
    await section();
  });

  it("is created once its new folder is trusted, and discarded only when asked twice", async () => {
    const { git } = open("no-worktree", details);
    tap(await named("Create worktree…"));
    expect(await dialog().findByText(/Do you trust that folder\?/)).toBeVisible();
    tap(dialog().getByRole("button", { name: "Trust and create" }));
    await waitFor(() => expect(status()).toHaveTextContent("The worktree is ready."));
    tap(await ready("Discard…"));
    expect(await dialog().findByText(/are deleted from your Mac/)).toBeVisible();
    tap(dialog().getByRole("button", { name: "Discard worktree" }));
    await waitFor(() => expect(status()).toHaveTextContent("The worktree is gone."));
    expect(git.asked.map(({ request }) => request.action)).toEqual(["createWorktree", "discardWorktree"]);
  });

  it("says what a discard loses", async () => {
    open("uncommitted", details);
    tap(await ready("Discard…"));
    expect(await dialog().findByText("Changes that are not committed are lost.")).toBeVisible();
    expect(dialog().getByText("4 commits that are not in main will be lost.")).toBeVisible();
  });

  it("is the story's for a sub-ticket, which cannot discard it", async () => {
    open("ready", { screen: "ticket", ticketId: "t-951" });
    expect(await (await section()).findByText(/Shared with TKT-949/)).toBeVisible();
    expect((await section()).queryByRole("button", { name: "Discard…" })).toBeNull();
  });

  it("is not offered where no agent can work", async () => {
    open("no-worktree", { screen: "ticket", ticketId: "t-640" });
    await screen.findByRole("heading", { name: "Pick a sound for the last minute" });
    expect(screen.queryByRole("region", { name: "Worktree" })).toBeNull();
  });
});
