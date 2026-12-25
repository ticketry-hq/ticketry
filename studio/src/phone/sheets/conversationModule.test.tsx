import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { demoConversation } from "../demo/demoConversations";
import type { DemoMac } from "../demo/demoMac";
import { DEMO_MODULES } from "../demo/demoTickets";
import { button, renderDemoPhone, tap } from "../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../demo/windowWidth";

beforeEach(() => localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

const home = (moduleId: string | null) => ({ screen: "home", moduleId }) as const;
const without = (id: string) => DEMO_MODULES.filter((module) => module.id !== id);
const hide = (id: string) => (mac: DemoMac) => mac.change({
  modules: without(id), hiddenModules: DEMO_MODULES.filter((module) => module.id === id),
});
const remove = (id: string) => (mac: DemoMac) => mac.change({ modules: without(id), hiddenModules: [] });

const sheet = () => within(screen.getByRole("dialog"));
const inSheet = (name: string | RegExp) => sheet().getByRole("button", { name });
const modules = () => within(sheet().getByRole("group", { name: "Module" })).getAllByRole("button");
const chosen = () => modules().filter((one) => one.getAttribute("aria-pressed") === "true").map((one) => one.textContent);
const say = (text: string) => fireEvent.change(sheet().getByLabelText("First message"), { target: { value: text } });
const openFromMenu = (name = /^New conversation/) => {
  tap(button("Add or search"));
  tap(within(screen.getByText("Search tickets").parentElement!).getByRole("button", { name }));
};
const openHere = () => tap(within(screen.getByRole("region", { name: "Conversations" }))
  .getByRole("button", { name: "New conversation" }));
const starts = (mac: DemoMac) => mac.calls.filter(({ action }) => action === "startConversation").map(({ input }) => input);
const GONE = "Its module is no longer in Ticketry. Choose another one.";
const MAY_HAVE_STARTED = /^An agent may already have started there\./;

/** Words written for Shopping, in an app closed since. */
function keepDraftForShopping(open: () => void): void {
  const phone = renderDemoPhone(home("sh"));
  open();
  say("Which shop is closest?");
  expect(chosen()).toEqual(["Shopping"]);
  phone.unmount();
}

describe("a module hidden on the Mac", () => {
  it.each([
    ["the + menu", openFromMenu],
    ["the module's own button", openHere],
  ])("is shown as chosen for the draft kept for it, written from %s", async (_from, open) => {
    keepDraftForShopping(() => open());
    const { mac } = renderDemoPhone(home("re"), hide("sh"));
    openFromMenu();
    expect(chosen()).toEqual(["Shopping"]);
    tap(inSheet("Start"));
    await screen.findByLabelText("Message Claude");
    expect(starts(mac)).toMatchObject([{ moduleId: "sh", text: "Which shop is closest?" }]);
  });

  it("is shown as chosen after its chat was stopped from Now", async () => {
    const { mac } = renderDemoPhone(home(null), (demo) => {
      hide("sh")(demo);
      demo.change({ conversations: [demoConversation("c-aisles", "Rename the aisles", "working", 3, { moduleId: "sh" })] });
    });
    tap(within(screen.getByRole("region", { name: "Now" })).getByRole("button", { name: /Rename the aisles/ }));
    tap(button("More actions"));
    tap(button("Stop agent…"));
    tap(inSheet("Stop agent"));
    tap(await screen.findByRole("button", { name: "New conversation…" }));
    expect(chosen()).toEqual(["Shopping"]);
    say("Go on");
    tap(inSheet("Start"));
    await waitFor(() => expect(starts(mac)).toMatchObject([{ moduleId: "sh" }]));
  });

  it("is chosen on an iPad too, where it has no tab", async () => {
    keepDraftForShopping(openHere);
    setWindowWidth(SIDEWAYS);
    renderDemoPhone(home("re"), hide("sh"));
    await screen.findByRole("button", { name: "Modules" });
    openHere();
    expect(chosen()).toEqual(["Shopping"]);
    expect(inSheet("Start")).toBeEnabled();
  });

  it("is offered when the Mac hides every module", () => {
    renderDemoPhone(home(null), (mac) => mac.change({ modules: [], hiddenModules: DEMO_MODULES }));
    openFromMenu();
    expect(modules()).toHaveLength(DEMO_MODULES.length);
    expect(chosen()).toHaveLength(1);
    expect(sheet().queryByText(/^Add a module/)).toBeNull();
  });
});

describe("a module removed on the Mac", () => {
  it.each([
    ["the + menu", openFromMenu],
    ["the module's own button", openHere],
  ])("is never replaced silently for a draft written from %s", async (_from, open) => {
    keepDraftForShopping(() => open());
    const { mac } = renderDemoPhone(home("re"), remove("sh"));
    openFromMenu();
    expect(sheet().getByLabelText("First message")).toHaveValue("Which shop is closest?");
    expect(sheet().getByText(GONE)).toBeVisible();
    expect(chosen()).toEqual([]);
    expect(inSheet("Start")).toBeDisabled();
    // Other words are still for that module, and the form does not send by Return either.
    say("Which shop is open?");
    expect(chosen()).toEqual([]);
    fireEvent.submit(sheet().getByLabelText("First message"));
    expect(starts(mac)).toEqual([]);

    tap(inSheet("Photos"));
    expect(sheet().queryByText(GONE)).toBeNull();
    expect(chosen()).toEqual(["Photos"]);
    tap(inSheet("Start"));
    await screen.findByLabelText("Message Claude");
    expect(starts(mac)).toMatchObject([{ moduleId: "ph", text: "Which shop is open?" }]);
  });

  it("asks for another one on an iPad too, whichever module's button opens the sheet", async () => {
    keepDraftForShopping(openHere);
    setWindowWidth(SIDEWAYS);
    renderDemoPhone(home("re"), remove("sh"));
    await screen.findByRole("button", { name: "Modules" });
    openHere();
    expect(sheet().getByText(GONE)).toBeVisible();
    expect(chosen()).toEqual([]);
    expect(inSheet("Start")).toBeDisabled();
    tap(inSheet("Recipes"));
    expect(inSheet("Start")).toBeEnabled();
  });

  it("asks for another one while the sheet is open, and keeps the agent that was picked", () => {
    const { mac } = renderDemoPhone(home("sh"));
    openFromMenu();
    say("Which shop is closest?");
    tap(inSheet("Codex"));
    act(() => remove("sh")(mac));
    expect(sheet().getByText(GONE)).toBeVisible();
    expect(sheet().queryByText(MAY_HAVE_STARTED)).toBeNull();
    expect(inSheet("Start")).toBeDisabled();
    tap(inSheet("Recipes"));
    expect(inSheet("Codex")).toHaveAttribute("aria-pressed", "true");
  });

  it("only gives way to the module in view when nothing was written", () => {
    const { mac } = renderDemoPhone(home("sh"));
    openHere();
    act(() => remove("sh")(mac));
    expect(chosen()).toEqual(["Recipes"]);
    expect(sheet().queryByText(GONE)).toBeNull();
  });

  it("says that an agent may be there when the answer to a start was lost", async () => {
    const { mac } = renderDemoPhone(home("sh"), (demo) => demo.failNext("startConversation", "Your Mac did not answer."));
    openHere();
    say("Which shop is closest?");
    tap(inSheet("Start"));
    await sheet().findByText("Your Mac did not answer.");
    act(() => remove("sh")(mac));
    expect(sheet().getByText(GONE)).toBeVisible();
    expect(sheet().getByText(MAY_HAVE_STARTED)).toBeVisible();
    expect(inSheet("Try again")).toBeDisabled();
    // Back on the board, the same words are the same start.
    act(() => mac.change({ modules: DEMO_MODULES }));
    expect(chosen()).toEqual(["Shopping"]);
    act(() => remove("sh")(mac));
    tap(inSheet("Recipes"));
    expect(sheet().queryByText(MAY_HAVE_STARTED)).toBeNull();
    tap(inSheet("Try again"));
    await screen.findByLabelText("Message Claude");
    const [first, second] = starts(mac);
    expect(second).toMatchObject({ moduleId: "re" });
    expect(second.requestId).not.toBe(first.requestId);
  });

  it("asks for a module on the Mac only when there is none left", () => {
    const { mac } = renderDemoPhone(home("sh"));
    openHere();
    say("Which shop is closest?");
    act(() => mac.change({ modules: [], hiddenModules: [] }));
    expect(sheet().getByText("Add a module in Ticketry on your Mac first.")).toBeVisible();
    expect(sheet().queryByText(GONE)).toBeNull();
    expect(inSheet("Start")).toBeDisabled();
  });
});

it("a new idea whose module was removed waits for another one too", async () => {
  const { mac } = renderDemoPhone(home("re"));
  openFromMenu(/^New idea/);
  fireEvent.change(sheet().getByLabelText("Idea"), { target: { value: "Sort by aisle" } });
  tap(inSheet("Shopping"));
  act(() => remove("sh")(mac));
  expect(sheet().getByText(GONE)).toBeVisible();
  expect(chosen()).toEqual([]);
  expect(inSheet("Save to Ideas")).toBeDisabled();
  tap(inSheet("Photos"));
  tap(inSheet("Save to Ideas"));
  await screen.findByText("Saved to Photos");
});
