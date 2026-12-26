import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import type { Place } from "../../navigation/navigationStack";
import { drawDiffsInTests } from "../demo/changes/drawDiffsInTests";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

const recipes = { screen: "home", moduleId: "re" } as const;
async function open(at: Place = recipes, arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone(at, arrange);
  await screen.findByRole("button", { name: "Modules" });
  return phone;
}
const narrow = () => setWindowWidth(BESIDE);
const widen = async () => {
  setWindowWidth(SIDEWAYS);
  await screen.findByRole("button", { name: "Modules" });
};
const tab = (name: string | RegExp) =>
  within(screen.getByRole("navigation", { name: "Modules" })).getByRole("button", { name });
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const toShow = (name: string) => waitFor(() => expect(heading()).toBe(name));

describe("a module tab of the narrow window", () => {
  const nobodyWaits = (mac: DemoMac) => mac.change({ runs: new Map() });

  it("leaves Now, which otherwise is still there when the window widens", async () => {
    await open(recipes, nobodyWaits);
    tap(button("Now"));
    expect(screen.getByText("Nothing needs you.")).toBeVisible();
    narrow();
    await widen();
    expect(screen.getByText("Nothing needs you.")).toBeVisible();
    narrow();
    tap(tab("Shopping"));
    await waitFor(() => expect(tab("Shopping")).toHaveAttribute("aria-current", "true"));
    await widen();
    await toShow("Shopping");
  });

  it("leaves the changes of a module's folder, which otherwise are still there", async () => {
    drawDiffsInTests();
    await open({ screen: "changes", moduleId: "re", ticketId: null });
    await screen.findByRole("heading", { name: "Recipes, its own folder" });
    narrow();
    // The tab that is shown already is no choice.
    tap(tab(/^Recipes/));
    await widen();
    await screen.findByRole("heading", { name: "Recipes, its own folder" });
    narrow();
    tap(tab(/^All/));
    await waitFor(() => expect(tab(/^All/)).toHaveAttribute("aria-current", "true"));
    tap(tab("Timers"));
    await widen();
    await toShow("Timers");
  });
});

describe("what was opened in the narrow window", () => {
  const search = async (query: string, row: RegExp) => {
    fireEvent.change(await screen.findByLabelText("Search all tickets"), { target: { value: query } });
    tap(screen.getByRole("button", { name: row }));
  };

  it("goes back to the hits of the search it came from, in the module's list", async () => {
    setWindowWidth(BESIDE);
    renderDemoPhone({ screen: "search" });
    await search("leftovers", /^Suggest a dinner/);
    await widen();
    await toShow("Suggest a dinner from leftovers");
    tap(button("Back to Search"));
    await toShow("Recipes");
    expect(screen.getByLabelText("Search Recipes")).toHaveValue("leftovers");
    expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  });

  it("goes back to its module when it came from All", async () => {
    setWindowWidth(BESIDE);
    renderDemoPhone({ screen: "ticket", ticketId: "t-716" });
    await widen();
    await toShow("Suggest a dinner from leftovers");
    fireEvent.keyDown(document.body, { key: "Escape" });
    await toShow("Recipes");
  });

  it("stays open when no module is open on this iPad, and opens none", async () => {
    await open();
    for (const name of ["Recipes", "Shopping", "Timers", "Photos"]) tap(button(`Close ${name}`));
    expect(heading()).toBe("No modules open");
    narrow();
    tap(button("Add or search"));
    tap(button("Search tickets"));
    await search("leftovers", /^Suggest a dinner/);
    await widen();
    await toShow("Suggest a dinner from leftovers");
    expect(button("Show the list")).toBeDisabled();
    expect(within(screen.getByRole("navigation", { name: "Modules" })).queryAllByRole("button")).toEqual([]);
    tap(button("Back to Search"));
    await toShow("No modules open");
  });
});

describe("behind the narrow screens", () => {
  const design = { screen: "ticket", ticketId: "t-915", documentId: "doc-design" } as const;
  const frames = () => [...document.querySelectorAll("iframe")];

  it("a design's frame stays the same one, out of reach", async () => {
    await open(design);
    await waitFor(() => expect(frames()).toHaveLength(1));
    const [frame] = frames();
    narrow();
    expect(frames()).toEqual([frame]);
    expect(frame!.closest("[aria-hidden=true]")).toHaveAttribute("inert");
    expect(screen.getAllByRole("main")).toHaveLength(1);
    await widen();
    await waitFor(() => expect(frame!.parentElement).not.toHaveAttribute("inert"));
    expect(frames()).toEqual([frame]);
  });

  it("nothing of the wide layouts is there in a window that never was wide", async () => {
    setWindowWidth(BESIDE);
    renderDemoPhone(design);
    await screen.findByRole("heading", { level: 1 });
    expect(document.querySelector(".pad-body")).toBeNull();
  });
});
