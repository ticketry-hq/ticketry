import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { DemoMac } from "../../demo/demoMac";
import { DEMO_MODULES } from "../../demo/demoTickets";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";

beforeEach(() => {
  localStorage.clear();
  setWindowWidth(SIDEWAYS);
});
afterEach(() => vi.unstubAllGlobals());

async function open(arrange?: (mac: DemoMac) => void) {
  const phone = renderDemoPhone({ screen: "home", moduleId: "re" }, arrange);
  await screen.findByRole("button", { name: "Modules" });
  return phone;
}
const moduleTab = (name: RegExp) =>
  within(screen.getByRole("navigation", { name: "Modules" })).getByRole("button", { name });
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const inputs = (mac: DemoMac, action: string) => mac.calls.filter((call) => call.action === action).map(({ input }) => input);

describe("a new conversation", () => {
  const sheet = () => within(screen.getByRole("dialog", { name: "New conversation" }));
  const newHere = () => tap(within(screen.getByRole("region", { name: "Conversations" }))
    .getByRole("button", { name: "New conversation" }));
  const say = (text: string) => fireEvent.change(sheet().getByLabelText("First message"), { target: { value: text } });
  const close = () => fireEvent.keyDown(document.body, { key: "Escape" });

  it("whose answer was lost is asked of the same module again, wherever its sheet is opened", async () => {
    const { mac } = await open((demo) => demo.failNext("startConversation", "Your Mac did not answer."));
    newHere();
    say("Which pan?");
    tap(sheet().getByRole("button", { name: "Start" }));
    await sheet().findByText("Your Mac did not answer.");
    close();
    tap(moduleTab(/^Shopping/));
    newHere();
    expect(sheet().getByRole("button", { name: "Recipes" })).toHaveAttribute("aria-pressed", "true");
    tap(sheet().getByRole("button", { name: "Start" }));
    await waitFor(() => expect(heading()).toBe("Untitled conversation"));
    const [first, second] = inputs(mac, "startConversation");
    expect(second).toEqual(first);
  });

  it("begins in the module of its button while there are no words yet", async () => {
    await open();
    newHere();
    close();
    tap(moduleTab(/^Shopping/));
    newHere();
    expect(sheet().getByRole("button", { name: "Shopping" })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("a module the Mac hides, open on this iPad", () => {
  const hideShopping = (demo: DemoMac) => demo.change({
    modules: DEMO_MODULES.filter(({ id }) => id !== "sh"),
    hiddenModules: DEMO_MODULES.filter(({ id }) => id === "sh"),
  });
  const openShopping = async () => {
    tap(button("Modules"));
    tap(within(await screen.findByRole("dialog", { name: "Modules" })).getByRole("button", { name: /^Shopping/ }));
  };

  it("is offered and chosen for a new conversation and a new idea, and can be chosen again", async () => {
    const { mac } = await open(hideShopping);
    await openShopping();
    tap(within(screen.getByRole("region", { name: "Conversations" })).getByRole("button", { name: "New conversation" }));
    const choice = (name: string) => within(screen.getByRole("dialog")).getByRole("button", { name });
    expect(choice("Shopping")).toHaveAttribute("aria-pressed", "true");
    tap(choice("Photos"));
    tap(choice("Shopping"));
    fireEvent.change(screen.getByLabelText("First message"), { target: { value: "Which shop?" } });
    tap(choice("Start"));
    await waitFor(() => expect(heading()).toBe("Untitled conversation"));
    expect(inputs(mac, "startConversation")).toMatchObject([{ moduleId: "sh" }]);
    act(() => setWindowWidth(390));
    tap(button("Back"));
    tap(await screen.findByRole("button", { name: "Add or search" }));
    tap(button(/^New idea/));
    expect(choice("Shopping")).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps its count of waiting agents on its tab in a narrow window, and stays out of All", async () => {
    await open((demo) => {
      hideShopping(demo);
      demo.setRun(806, "question", 2);
    });
    await openShopping();
    expect(moduleTab(/^Shopping 1 waiting for you/)).toBeVisible();
    act(() => setWindowWidth(390));
    expect(moduleTab(/^Shopping 1/)).toBeVisible();
    tap(moduleTab(/^All/));
    expect(within(screen.getByRole("region", { name: "Modules" })).queryByRole("button", { name: /^Shopping/ })).toBeNull();
  });
});

describe("a captured idea", () => {
  const box = () => screen.getByLabelText<HTMLInputElement>("Capture an idea");
  const write = (value: string) => fireEvent.change(box(), { target: { value } });

  it("keeps the module and details it was given in the full sheet, and says so", async () => {
    const { mac } = await open();
    write("Label the jars");
    act(() => setWindowWidth(390));
    tap(button("Add or search"));
    tap(button(/^New idea/));
    fireEvent.change(screen.getByLabelText("Details"), { target: { value: "By shelf" } });
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Photos" }));
    tap(button("Close"));
    act(() => setWindowWidth(SIDEWAYS));
    const goesTo = await screen.findByRole("button", { name: "Goes to Photos, with details" });
    tap(goesTo);
    expect(screen.getByLabelText("Details")).toHaveValue("By shelf");
    fireEvent.keyDown(document.body, { key: "Escape" });
    tap(button("Save"));
    await screen.findByText("Saved to Photos");
    expect(inputs(mac, "captureIdea")).toEqual([{ moduleId: "ph", name: "Label the jars", description: "By shelf" }]);
    // It went elsewhere, so what is on screen stays, and the new ticket offers itself.
    expect(moduleTab(/^Recipes/)).toHaveAttribute("aria-current", "true");
    tap(button("Open"));
    await waitFor(() => expect(heading()).toBe("Label the jars"));
    expect(moduleTab(/^Photos/)).toHaveAttribute("aria-current", "true");
    expect(box()).toHaveValue("");
  });

  it("does not take the person away from what they opened while it was saved", async () => {
    const { mac } = await open();
    Object.assign(mac.pace, { answer: 60 });
    write("Label the jars");
    tap(button("Save"));
    tap(button(/^Share the steps/));
    const reading = heading();
    await screen.findByText("Saved to Recipes");
    expect(heading()).toBe(reading);
    tap(button("Open"));
    await waitFor(() => expect(heading()).toBe("Label the jars"));
  });

  it("does not close a sheet opened while it was saved, or another module", async () => {
    const { mac } = await open();
    Object.assign(mac.pace, { answer: 60 });
    write("Label the jars");
    tap(button("Save"));
    tap(button("Modules"));
    await screen.findByText("Saved to Recipes");
    expect(screen.getByRole("dialog", { name: "Modules" })).toBeVisible();
    fireEvent.keyDown(document.body, { key: "Escape" });
    write("Another one");
    tap(button("Save"));
    tap(moduleTab(/^Shopping/));
    await waitFor(() => expect(inputs(mac, "captureIdea")).toHaveLength(2));
    await waitFor(() => expect(box()).toHaveValue(""));
    expect(moduleTab(/^Shopping/)).toHaveAttribute("aria-current", "true");
  });
});
