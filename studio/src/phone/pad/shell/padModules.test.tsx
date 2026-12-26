import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { DEMO_MODULES } from "../../demo/demoTickets";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { drawDiffsInTests } from "../demo/changes/drawDiffsInTests";
import type { Place } from "../../navigation/navigationStack";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

const recipes = { screen: "home", moduleId: "re" } as const;
const picker = { screen: "ticket", ticketId: "t-949" } as const;

async function open(at: Place = recipes, arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone(at, arrange);
  await screen.findByRole("button", { name: "Modules" });
  return phone;
}
const strip = () => screen.getByRole("navigation", { name: "Modules" });
const tabs = () => within(strip()).queryAllByRole("button")
  .map((tab) => tab.getAttribute("aria-label") ?? tab.firstChild?.textContent)
  .filter((name) => !name?.startsWith("Close "));
const current = () => strip().querySelector("[aria-current=true]")?.firstChild?.textContent;
const tab = (name: string) => within(strip()).getByRole("button", { name: new RegExp(`^${name}`) });
const row = (name: RegExp) => within(screen.getByRole("complementary")).getByRole("button", { name });
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
/** Leaving what is open goes through the browser's own history, which answers later. */
const toShow = (name: string) => waitFor(() => expect(heading()).toBe(name));
const openMenu = async () => {
  tap(button("Modules"));
  return within(await screen.findByRole("dialog", { name: "Modules" }));
};

describe("the modules open on this iPad", () => {
  it("start as the Mac's own tabs and are then its own", async () => {
    const hidden = DEMO_MODULES.filter(({ id }) => id === "ti");
    const shown = DEMO_MODULES.filter(({ id }) => id !== "ti");
    const { mac } = await open(recipes, (demo) => demo.change({ modules: shown, hiddenModules: hidden }));
    expect(tabs()).toEqual(["Recipes", "Shopping", "Photos"]);
    const menu = await openMenu();
    expect(within(menu.getByRole("region", { name: "Closed" })).getAllByRole("button")).toHaveLength(1);
    tap(menu.getByRole("button", { name: "Timers" }));
    expect(tabs()).toEqual(["Recipes", "Shopping", "Photos", "Timers"]);
    expect(current()).toBe("Timers");
    // What the person hides or adds on the Mac changes nothing here.
    act(() => mac.change({
      modules: [...shown.slice(1), { id: "new", name: "Newer", folderLinked: true }],
      hiddenModules: [...hidden, shown[0]!],
    }));
    expect(tabs()).toHaveLength(4);
    expect(tabs()).not.toContain("Newer");
    expect(mac.calls).toEqual([]);
  });

  it("close to the next one, come back with Undo at the same place, and end on a clear screen", async () => {
    await open(picker);
    expect(heading()).toBe("Add a searchable cookbook picker");
    tap(button("Close Recipes"));
    expect(tabs()).toEqual(["Shopping", "Timers", "Photos"]);
    await toShow("Shopping");
    tap(button("Undo"));
    await toShow("Add a searchable cookbook picker");
    expect(current()).toBe("Recipes");
    tap(button("Close Recipes"));
    await toShow("Shopping");
    for (const name of ["Shopping", "Timers", "Photos"]) tap(button(`Close ${name}`));
    expect(heading()).toBe("No modules open");
    expect(button("Show the list")).toBeDisabled();
    tap(button("Open a module"));
    tap(within(await screen.findByRole("dialog")).getByRole("button", { name: /^Photos/ }));
    expect(tabs()).toEqual(["Photos"]);
    expect(heading()).toBe("Photos");
  });

  it("undo only the closing that was chosen, also from the sheet that stays open", async () => {
    await open();
    tap(button("Close Recipes"));
    await toShow("Shopping");
    // Another module is closed and opened again before Undo.
    let menu = await openMenu();
    tap(menu.getByRole("button", { name: "Close Timers" }));
    tap(menu.getByRole("button", { name: "Undo" }));
    expect(tabs()).toEqual(["Shopping", "Timers", "Photos"]);
    tap(menu.getByRole("button", { name: "Close Timers" }));
    fireEvent.keyDown(document.body, { key: "Escape" });
    tap(button("Close Shopping"));
    await toShow("Photos");
    menu = await openMenu();
    tap(menu.getByRole("button", { name: /^Timers/ }));
    await toShow("Timers");
    tap(button("Undo"));
    await toShow("Shopping");
    expect(tabs()).toEqual(["Shopping", "Timers", "Photos"]);
  });

  it("are found by typing, and Return opens the first", async () => {
    await open();
    const menu = await openMenu();
    const field = menu.getByLabelText("Find a module");
    expect(field).toHaveFocus();
    fireEvent.change(field, { target: { value: "zzz" } });
    expect(menu.getByText("No module with that name.")).toBeVisible();
    fireEvent.change(field, { target: { value: "sho" } });
    fireEvent.submit(field);
    expect(heading()).toBe("Shopping");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("each open where the person left them, also after a restart", async () => {
    const { unmount } = await open();
    tap(row(/^Suggest a dinner/));
    tap(tab("Shopping"));
    await toShow("Shopping");
    tap(tab("Recipes"));
    expect(heading()).toBe("Suggest a dinner from leftovers");
    unmount();
    // The page starts with nothing in its history, as after a restart.
    await open({ screen: "home", moduleId: null });
    expect(heading()).toBe("Suggest a dinner from leftovers");
    expect(current()).toBe("Recipes");
  });

  it("keep the way back from what was opened out of a Story, also after a restart", async () => {
    drawDiffsInTests();
    const { unmount } = await open({ screen: "agent", ticketId: "t-949" });
    tap(within(screen.getByRole("navigation", { name: "Parts of TKT-949" })).getByRole("button", { name: "Details" }));
    tap(await screen.findByRole("button", { name: "See changes" }));
    const back = "Back to Add a searchable cookbook picker";
    await screen.findByRole("button", { name: back });
    tap(tab("Shopping"));
    await toShow("Shopping");
    tap(tab("Recipes"));
    await screen.findByRole("button", { name: back });
    unmount();
    await open({ screen: "home", moduleId: null });
    tap(await screen.findByRole("button", { name: back }));
    await screen.findByRole("region", { name: "Worktree" });
    // One more step is the module's own list.
    fireEvent.keyDown(document.body, { key: "Escape" });
    await toShow("Recipes");
  });

  it("have no way back from their own folder but the list", async () => {
    drawDiffsInTests();
    await open();
    tap(row(/^Changes/));
    await screen.findByRole("heading", { name: "Recipes, its own folder" });
    tap(tab("Shopping"));
    await toShow("Shopping");
    tap(tab("Recipes"));
    await screen.findByRole("heading", { name: "Recipes, its own folder" });
    expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  });

  it("open on nothing, and say so, when what was open there is gone", async () => {
    const { mac, unmount } = await open();
    tap(row(/^Suggest a dinner/));
    unmount();
    const without = mac.read().tickets.filter(({ id }) => id !== "t-716");
    await open({ screen: "home", moduleId: null }, (demo) => demo.change({ tickets: without }));
    await toShow("Recipes");
    expect(screen.getByText("What you had open here is gone.")).toBeVisible();
  });

  it("are the tabs of the narrow window too, where All still lists every module", async () => {
    await open();
    tap(button("Close Recipes"));
    setWindowWidth(BESIDE);
    const narrow = within(screen.getByRole("navigation", { name: "Modules" }));
    expect(narrow.queryByRole("button", { name: /^Recipes/ })).toBeNull();
    tap(narrow.getByRole("button", { name: /^All/ }));
    expect(screen.getByRole("button", { name: /^Recipes/ })).toBeVisible();
  });
});

describe("a module's list", () => {
  it("saves an idea with Command-Return and opens it", async () => {
    const { mac } = await open();
    const box = screen.getByLabelText("Capture an idea");
    fireEvent.change(box, { target: { value: "Count the eggs" } });
    fireEvent.keyDown(box, { key: "Enter", metaKey: true });
    await waitFor(() => expect(heading()).toBe("Count the eggs"));
    expect(mac.calls.map(({ input }) => input.name)).toEqual(["Count the eggs"]);
    expect(screen.getByText("Saved to Recipes")).toBeVisible();
    expect(screen.getByLabelText("Capture an idea")).toHaveValue("");
  });

  it("keeps the words of an idea the Mac did not take", async () => {
    await open(recipes, (mac) => mac.failNext("captureIdea", "Your Mac did not answer."));
    const box = screen.getByLabelText("Capture an idea");
    fireEvent.change(box, { target: { value: "Count the eggs" } });
    tap(button("Save"));
    expect(await screen.findByText("New idea: Your Mac did not answer.")).toBeVisible();
    expect(box).toHaveValue("Count the eggs");
  });

  it("remembers a folded state, which still counts who waits inside", async () => {
    const { unmount } = await open();
    const review = () => within(screen.getByRole("region", { name: "Review" }));
    tap(review().getByRole("button", { name: /^Review/ }));
    expect(review().queryByRole("button", { name: /searchable cookbook/ })).toBeNull();
    expect(review().getByLabelText("1 waiting for you")).toBeVisible();
    // Finished work starts folded.
    expect(button(/^Done/)).toHaveAttribute("aria-expanded", "false");
    unmount();
    await open();
    expect(review().getByRole("button", { name: /^Review/ })).toHaveAttribute("aria-expanded", "false");
  });

  it("unfolds a Story's sub-tickets and opens one", async () => {
    await open();
    expect(screen.queryByRole("button", { name: /^Use the picker/ })).toBeNull();
    tap(button("Sub-tickets of TKT-949"));
    tap(row(/^Use the picker/));
    expect(heading()).toBe("Use the picker from the keyboard");
  });

  it("is hidden and shown, and stays so after a restart", async () => {
    const { unmount } = await open();
    tap(button("Hide the list"));
    expect(screen.queryByRole("complementary")).toBeNull();
    unmount();
    await open();
    expect(screen.queryByRole("complementary")).toBeNull();
    tap(button("Show the list"));
    expect(screen.getByRole("complementary", { name: "Recipes" })).toBeVisible();
  });
});
