import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { demoGitOf } from "../demo/changes/demoChangesData";
import { drawDiffsInTests } from "../demo/changes/drawDiffsInTests";
import type { ChangesSituation } from "../demo/changes/demoCheckouts";

const checkout = { moduleId: "re", ticketId: "t-949" };

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
  drawDiffsInTests();
});
afterEach(() => vi.unstubAllGlobals());

function open(situation: ChangesSituation) {
  const { mac } = renderDemoPhone({ screen: "changes", ...checkout }, (demo) => { demo.situation.changes = situation; });
  return { mac, git: demoGitOf(mac) };
}
const ready = async (name: string) => {
  await waitFor(() => expect(button(name)).toBeEnabled());
  return button(name);
};
const dialog = () => within(screen.getByRole("dialog"));
const merge = (branch = "main") => dialog().getByRole("button", { name: `Merge into ${branch}` });
const status = () => screen.getByRole("status", { name: "Git on your Mac" });
const setLive = (mac: DemoMac, live: boolean) =>
  act(() => mac.change({ connection: live ? { state: "live" } : { state: "offline", since: new Date().toISOString() } }));

async function openMerge(situation: ChangesSituation) {
  const phone = open(situation);
  tap(await ready("Merge…"));
  await screen.findByRole("dialog", { name: "Merge" });
  return phone;
}

describe("merging", () => {
  it("names both branches, both commits and the folder, and starts on Cancel", async () => {
    const { mac, git } = await openMerge("ready");
    const sheet = screen.getByRole("dialog", { name: "Merge" });
    for (const fact of ["wt/TKT-949-searchable-cookbook-picker", "9d0e4f7", "main", "3f2a1bc", "/Users/sample/Projects/recipes"]) {
      expect(sheet).toHaveTextContent(fact);
    }
    expect(dialog().getByRole("button", { name: "Cancel" })).toHaveFocus();
    await waitFor(() => expect(merge()).toBeEnabled());
    const state = mac.read().tickets.find(({ id }) => id === "t-949")!.stateId;
    tap(merge());
    await waitFor(() => expect(status()).toHaveTextContent("Merged into main. The ticket stays where it is."));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(git.asked).toHaveLength(1);
    expect(mac.read().tickets.find(({ id }) => id === "t-949")!.stateId).toBe(state);
    expect(screen.getByText("Everything here is already in main.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Merge…" })).toBeNull();
  });

  it("asks again when the branches moved, and never merges the new preview by itself", async () => {
    const { git } = await openMerge("moved-meanwhile");
    await waitFor(() => expect(merge()).toBeEnabled());
    tap(merge());
    expect(await dialog().findByRole("alert")).toHaveTextContent("Nothing was merged. The branches changed after you looked");
    expect(dialog().getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(screen.getByRole("dialog")).toHaveTextContent("2b7c6d5");
    await waitFor(() => expect(merge()).toBeEnabled());
    expect(git.asked).toHaveLength(1);
    tap(merge());
    await waitFor(() => expect(status()).toHaveTextContent("Merged into main."));
    expect(git.asked.map(({ request }) => "token" in request && request.token)).toEqual(["preview-1", "preview-2"]);
    expect(git.asked[1].operationId).not.toBe(git.asked[0].operationId);
  });

  it("waits for a new preview after the Mac was away", async () => {
    const { mac, git } = await openMerge("ready");
    await waitFor(() => expect(merge()).toBeEnabled());
    setLive(mac, false);
    expect(merge()).toBeDisabled();
    act(() => git.moveDestination(checkout));
    setLive(mac, true);
    expect(merge()).toBeDisabled();
    await waitFor(() => expect(merge()).toBeEnabled());
    expect(dialog().getByRole("alert")).toHaveTextContent("This changed while you were looking.");
    expect(git.asked).toEqual([]);
  });

  it("is out of date once the ticket's agent has moved on", async () => {
    const { mac } = await openMerge("ready");
    await waitFor(() => expect(merge()).toBeEnabled());
    act(() => mac.setRun(951, "result", 0));
    expect(merge()).toBeDisabled();
    await waitFor(() => expect(merge()).toBeEnabled());
  });

  it("waits for a fresh preview when a second agent on a sub-ticket ends", async () => {
    const { mac } = await openMerge("ready");
    await waitFor(() => expect(merge()).toBeEnabled());
    act(() => { mac.addRun(951, "working", 1, { id: "second" }); });
    expect(merge()).toBeDisabled();
    await waitFor(() => expect(merge()).toBeEnabled());
    act(() => mac.change({ moreRuns: [] }));
    expect(merge()).toBeDisabled();
    await waitFor(() => expect(merge()).toBeEnabled());
  });

  it("lets the person choose where to, when the Mac cannot tell", async () => {
    await openMerge("choose-branch");
    expect(dialog().getByRole("button", { name: "Merge" })).toBeDisabled();
    fireEvent.change(dialog().getByRole("combobox", { name: "Merge into" }), { target: { value: "autumn-menu" } });
    await waitFor(() => expect(merge("autumn-menu")).toBeEnabled());
    tap(merge("autumn-menu"));
    await waitFor(() => expect(status()).toHaveTextContent("Merged into autumn-menu."));
  });
});

describe("a conflict", () => {
  const section = () => within(screen.getByRole("region", { name: "Merge conflict" }));

  it("shows its files after a merge that stopped, and Finish waits for them", async () => {
    await openMerge("merge-conflicts");
    await waitFor(() => expect(merge()).toBeEnabled());
    tap(merge());
    await screen.findByRole("region", { name: "Merge conflict" });
    expect(status()).toHaveTextContent("The merge stopped at a conflict.");
    expect(section().getAllByRole("listitem").map((one) => one.textContent))
      .toEqual(["src/cookbooks/CookbookPicker.tsx", "docs/cookbooks.md"]);
    expect(section().getByRole("button", { name: "Finish merge…" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Merge…" })).toBeNull();
  });

  it("is given to an agent in the module, whose chat then opens", async () => {
    const { mac } = open("conflict");
    tap(await ready("Resolve with an agent"));
    await screen.findByRole("heading", { name: "Untitled conversation" });
    const [{ action, input }] = mac.calls;
    expect(action).toBe("startConversation");
    expect(input).toMatchObject({ moduleId: "re", agent: null });
    expect(input.text).toContain("Checkout: /Users/sample/Projects/recipes");
    expect(input.text).toContain("- docs/cookbooks.md");
  });

  it("keeps the same request when the agent did not start", async () => {
    const { mac } = open("conflict");
    mac.failNext("startConversation", "Chat is not running on your Mac.");
    tap(await ready("Resolve with an agent"));
    expect(await section().findByRole("alert")).toHaveTextContent("Chat is not running on your Mac.");
    tap(button("Resolve with an agent"));
    await screen.findByRole("heading", { name: "Untitled conversation" });
    expect(mac.calls[1].input.requestId).toBe(mac.calls[0].input.requestId);
  });

  it.each([
    ["resolved", "Finish merge…", "Finish merge", "The merge is finished."],
    ["conflict", "Abort merge…", "Abort merge", "The merge was aborted."],
  ] as const)("when %s: %s asks first, under the merge's own id", async (situation, opens, yes, told) => {
    const { git } = open(situation);
    tap(await ready(opens));
    await waitFor(() => expect(dialog().getByRole("button", { name: "Cancel" })).toHaveFocus());
    tap(dialog().getByRole("button", { name: yes }));
    await waitFor(() => expect(status()).toHaveTextContent(told));
    expect(git.asked.map(({ operationId }) => operationId)).toEqual(["merge-1"]);
    expect(screen.queryByRole("region", { name: "Merge conflict" })).toBeNull();
  });
});
