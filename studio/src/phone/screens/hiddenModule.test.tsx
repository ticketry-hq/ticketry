import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { arrangeConversations } from "../demo/demoConversations";
import type { DemoMac } from "../demo/demoMac";
import { DEMO_MODULES } from "../demo/demoTickets";
import { button, renderDemoPhone, rows, tap } from "../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS } from "../demo/windowWidth";

beforeEach(() => localStorage.clear());
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const shopping = { screen: "home", moduleId: "sh" } as const;
const hide = (mac: DemoMac) => mac.change({
  modules: DEMO_MODULES.filter(({ id }) => id !== "sh"),
  hiddenModules: DEMO_MODULES.filter(({ id }) => id === "sh"),
});
const show = (mac: DemoMac) => mac.change({ modules: DEMO_MODULES, hiddenModules: [] });
const goOffline = (mac: DemoMac) =>
  mac.change({ connection: { state: "offline", since: new Date().toISOString() } });

const strip = () => within(screen.getByRole("navigation", { name: "Modules" }));
const tabs = () => strip().getAllByRole("button").map((tab) => tab.firstChild?.textContent);
const current = () => strip().getByRole("button", { current: true }).firstChild?.textContent;
const listed = (name: string) =>
  rows(screen.getByRole("region", { name })).map((row) => row.split(" | ").slice(0, 2).join(" | "));
const chosen = () => within(within(screen.getByRole("dialog")).getByRole("group", { name: "Module" }))
  .getAllByRole("button", { pressed: true }).map((one) => one.textContent);
const openFromMenu = (name: RegExp) => {
  tap(button("Add or search"));
  tap(within(screen.getByText("Search tickets").parentElement!).getByRole("button", { name }));
};

function expectAllWithoutShopping(): void {
  expect(tabs()).toEqual(["All", "Recipes", "Timers", "Photos"]);
  expect(current()).toBe("All");
  // What runs there is still in Now, with the module's name.
  expect(listed("Now")).toContain("Untitled conversation | Claude · Shopping · 25m");
  expect(listed("Now")).toContain("Compare two ways to merge shopping lists | TKT-806 · Shopping · 2m");
  const more = within(screen.getByRole("region", { name: "Conversations" })).queryByRole("button", { name: /^Show more/ });
  if (more) tap(more);
  expect(listed("Conversations")).toHaveLength(5);
  expect(listed("Conversations").filter((row) => row.includes("Shopping"))).toEqual([]);
  expect(screen.getByRole("region", { name: "Modules" })).toBeVisible();
}

describe("an iPhone open on a module the Mac hides", () => {
  it("goes to All at once, and only what runs there stays, in Now", () => {
    const { mac } = renderDemoPhone(shopping, arrangeConversations);
    expect(current()).toBe("Shopping");
    expect(listed("Conversations")).toHaveLength(3);
    act(() => hide(mac));
    expectAllWithoutShopping();
  });

  it("goes to All when it is reopened after the module was hidden", () => {
    renderDemoPhone(shopping, arrangeConversations).unmount();
    // No place given: the page finds its last one in the browser's history, as after a reload.
    renderDemoPhone(undefined, (mac) => {
      arrangeConversations(mac);
      hide(mac);
    });
    expectAllWithoutShopping();
  });

  it("goes to All when it was hidden while the phone was offline", () => {
    const { mac } = renderDemoPhone(shopping, arrangeConversations);
    act(() => goOffline(mac));
    expect(current()).toBe("Shopping");
    act(() => {
      hide(mac);
      mac.change({ connection: { state: "live" } });
    });
    expectAllWithoutShopping();
  });

  it("stays on All when the module comes back, with its tab to choose again", () => {
    const { mac } = renderDemoPhone(shopping, arrangeConversations);
    act(() => hide(mac));
    act(() => show(mac));
    expect(tabs()).toEqual(["All", "Recipes", "Shopping", "Timers", "Photos"]);
    expect(current()).toBe("All");
    tap(strip().getByRole("button", { name: /^Shopping/ }));
    expect(current()).toBe("Shopping");
    expect(listed("Conversations")).toHaveLength(3);
  });

  it("keeps its place when only an old saved board says the module is hidden", () => {
    const { mac } = renderDemoPhone(shopping, (demo) => {
      hide(demo);
      goOffline(demo);
    });
    expect(current()).toBe("All");
    act(() => {
      show(mac);
      mac.change({ connection: { state: "live" } });
    });
    expect(current()).toBe("Shopping");
  });

  it("keeps an open ticket of it, whose way back is then All", async () => {
    const { mac } = renderDemoPhone(shopping);
    tap(screen.getAllByRole("button", { name: /^Compare two ways to merge/ })[0]!);
    await screen.findByLabelText("Message Claude");
    act(() => hide(mac));
    expect(screen.getByLabelText("Message Claude")).toBeVisible();
    tap(button("Back"));
    await waitFor(() => expect(current()).toBe("All"));
    expect(tabs()).not.toContain("Shopping");
  });

  it.each([/^New conversation/, /^New idea/])("offers the first module, as on All, for %s", (name) => {
    const { mac } = renderDemoPhone(shopping);
    act(() => hide(mac));
    openFromMenu(name);
    expect(chosen()).toEqual(["Recipes"]);
  });

  it.each([
    [/^New conversation/, "First message"],
    [/^New idea/, "Idea"],
  ])("moves no words written for it, in %s", (name, field) => {
    const { mac } = renderDemoPhone(shopping);
    openFromMenu(name);
    fireEvent.change(screen.getByLabelText(field), { target: { value: "Sort by aisle" } });
    act(() => hide(mac));
    expect(chosen()).toEqual(["Shopping"]);
    tap(button("Close"));
    expect(current()).toBe("All");
    openFromMenu(name);
    expect(chosen()).toEqual(["Shopping"]);
  });

  it("returns to All after an idea was saved to it", async () => {
    const { mac } = renderDemoPhone(shopping);
    openFromMenu(/^New idea/);
    fireEvent.change(screen.getByLabelText("Idea"), { target: { value: "Sort by aisle" } });
    act(() => hide(mac));
    tap(button("Save to Ideas"));
    expect(await screen.findByText("Saved to Shopping")).toBeVisible();
    expect(mac.calls.map(({ input }) => input.moduleId)).toEqual(["sh"]);
    expect(current()).toBe("All");
  });
});

describe("an iPad open on a module the Mac hides", () => {
  beforeEach(() => {
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (iPad; CPU OS 26_0 like Mac OS X)");
  });

  it("keeps it in a narrow window too, with its tab and its ended conversations", async () => {
    setWindowWidth(SIDEWAYS);
    const { mac } = renderDemoPhone(shopping, arrangeConversations);
    await screen.findByRole("button", { name: "Modules" });
    act(() => hide(mac));
    expect(current()).toBe("Shopping");
    setWindowWidth(BESIDE);
    expect(tabs()).toContain("Shopping");
    expect(current()).toBe("Shopping");
    expect(listed("Conversations")).toHaveLength(3);
  });
});

it("a narrow window with its own open modules keeps the tab it shows", async () => {
  setWindowWidth(SIDEWAYS);
  const { mac } = renderDemoPhone(shopping, arrangeConversations);
  await screen.findByRole("button", { name: "Modules" });
  act(() => hide(mac));
  setWindowWidth(BESIDE);
  tap(strip().getByRole("button", { name: /^All/ }));
  tap(strip().getByRole("button", { name: /^Shopping/ }));
  expect(current()).toBe("Shopping");
});
