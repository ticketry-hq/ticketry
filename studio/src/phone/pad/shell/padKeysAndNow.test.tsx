import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { BESIDE, setWindowWidth, SIDEWAYS, UPRIGHT } from "../../demo/windowWidth";
import type { Place } from "../../navigation/navigationStack";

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
const column = () => within(screen.getByRole("complementary"));
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const press = (key: string, over: object = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...over });
const pane = () => screen.getAllByRole("main", { hidden: true })[0]!;

describe("Now", () => {
  it("lists who waits in every module, the longest first, and leads back after several", async () => {
    await open({ screen: "ticket", ticketId: "t-716" }, arrangeConversations);
    tap(button("Now, 4 waiting for you"));
    const waiting = within(column().getByRole("region", { name: "Needs you" })).getAllByRole("button").slice(1);
    expect(waiting.map((one) => one.querySelector("b")!.textContent)).toEqual([
      "Why are photos sideways?", "Add a searchable cookbook picker", "Cups or grams by default?",
      "Check photos load on a slow network",
    ]);
    expect(heading()).toBe("Why are photos sideways?");
    tap(button("Allow once"));
    // Answering offers the next one, still inside this one visit.
    tap(await screen.findByRole("button", { name: /^Next: / }));
    expect(heading()).toBe("Add a searchable cookbook picker");
    tap(column().getByRole("button", { name: /^Check photos load/ }));
    expect(heading()).toBe("Check photos load on a slow network");
    tap(button("Back to Suggest a dinner from leftovers"));
    await waitFor(() => expect(heading()).toBe("Suggest a dinner from leftovers"));
    expect(screen.getByRole("complementary", { name: "Recipes" })).toBeVisible();
  });

  it("opens a closed module's agent without opening its tab", async () => {
    await open(recipes);
    tap(button("Close Recipes"));
    tap(button("Now, 2 waiting for you"));
    tap(column().getByRole("button", { name: /^Add a searchable/ }));
    expect(heading()).toBe("Add a searchable cookbook picker");
    expect(within(screen.getByRole("navigation", { name: "Modules" })).queryByRole("button", { name: /^Recipes/ })).toBeNull();
  });

  it("only gains a mark when a new agent waits", async () => {
    const { mac } = await open({ screen: "ticket", ticketId: "t-716" });
    fireEvent.scroll(pane());
    mac.setRun(915, "question", 0);
    expect(await screen.findByRole("button", { name: "Now, 3 waiting for you" })).toBeVisible();
    expect(heading()).toBe("Suggest a dinner from leftovers");
  });
});

describe("the list that slides over an upright iPad", () => {
  beforeEach(() => setWindowWidth(UPRIGHT));

  it("closes by a choice, a tap beside it and Escape, and gives focus back to its button", async () => {
    await open();
    expect(screen.queryByRole("complementary")).toBeNull();
    const isBack = async () => {
      expect(screen.queryByRole("complementary")).toBeNull();
      await waitFor(() => expect(button("Show the list")).toHaveFocus());
      expect(pane().closest("[inert]")).toBeNull();
    };
    tap(button("Show the list"));
    expect(pane().closest("[inert]")).not.toBeNull();
    tap(column().getByRole("button", { name: /^Suggest a dinner/ }));
    await isBack();
    expect(heading()).toBe("Suggest a dinner from leftovers");
    tap(button("Show the list"));
    tap(button("Close the list"));
    await isBack();
    tap(button("Show the list"));
    press("Escape");
    await isBack();
    // The list was on top; the next Escape goes back.
    press("Escape");
    await waitFor(() => expect(heading()).toBe("Recipes"));
  });
});

describe("the keys", () => {
  it("search the module with Command-F, and Escape puts the search away", async () => {
    await open();
    press("f", { metaKey: true });
    const field = await screen.findByLabelText("Search Recipes");
    expect(field).toHaveFocus();
    fireEvent.change(field, { target: { value: "leftovers" } });
    expect(column().getAllByRole("button", { name: /TKT-/ })).toHaveLength(1);
    press("Escape");
    expect(screen.queryByLabelText("Search Recipes")).toBeNull();
    expect(button("Search this module")).toHaveFocus();
    expect(heading()).toBe("Recipes");
  });

  it("leave Now to search, open the list to search, and find a module when none is open", async () => {
    setWindowWidth(UPRIGHT);
    await open(recipes);
    tap(button("Now, 2 waiting for you"));
    press("f", { metaKey: true });
    expect(await screen.findByLabelText("Search Recipes")).toHaveFocus();
    press("Escape");
    press("Escape");
    for (const name of ["Recipes", "Shopping", "Timers", "Photos"]) tap(button(`Close ${name}`));
    press("f", { metaKey: true });
    expect(await screen.findByLabelText("Find a module")).toHaveFocus();
  });

  it("do nothing behind a sheet, which gives focus back to what opened it", async () => {
    await open();
    tap(button("New conversation"));
    const box = await screen.findByLabelText("First message");
    expect(box).toHaveFocus();
    expect(button("Hide the list").closest("[inert]")).not.toBeNull();
    press("f", { metaKey: true });
    expect(screen.queryByLabelText("Search Recipes")).toBeNull();
    press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(button("New conversation")).toHaveFocus();
  });

  it("start a conversation with Command-Return, where Return alone adds a line", async () => {
    const { mac } = await open();
    tap(button("New conversation"));
    const box = await screen.findByLabelText("First message");
    press("Enter", { metaKey: true });
    fireEvent.change(box, { target: { value: "Which pan?" } });
    press("Enter");
    expect(mac.calls).toEqual([]);
    press("Enter", { metaKey: true });
    await waitFor(() => expect(heading()).toBe("Untitled conversation"));
    expect(mac.calls).toHaveLength(1);
  });
});

describe("a window that changes its width", () => {
  it("keeps the ticket, its tab and the unsent reply", async () => {
    await open({ screen: "agent", ticketId: "t-951" });
    fireEvent.change(await screen.findByLabelText("Message Claude"), { target: { value: "Half a tho" } });
    for (const width of [UPRIGHT, BESIDE, SIDEWAYS]) {
      setWindowWidth(width);
      expect(await screen.findByLabelText("Message Claude")).toHaveValue("Half a tho");
    }
    expect(heading()).toBe("Share the steps that reopen a cookbook");
  });
});

it("keeps the board and the drafts while the Mac is away, and locks every change", async () => {
  await open(recipes, (mac) => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
  expect(screen.getByText(/^Mac offline\. Read only/)).toBeVisible();
  const box = screen.getByLabelText("Capture an idea");
  fireEvent.change(box, { target: { value: "Later" } });
  expect(button("Save")).toBeDisabled();
  expect(button("New conversation")).toBeDisabled();
  tap(column().getByRole("button", { name: /^Suggest a dinner/ }));
  expect(button("Move from Ideas")).toBeDisabled();
  expect(screen.getByLabelText("Capture an idea")).toHaveValue("Later");
});
