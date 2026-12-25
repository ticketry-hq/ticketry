import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { arrangeConversations, demoConversation } from "../demo/demoConversations";
import type { DemoMac } from "../demo/demoMac";
import { button, renderDemoPhone, rows, tap } from "../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../demo/windowWidth";

beforeEach(() => localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

const home = (moduleId: string | null) => ({ screen: "home", moduleId }) as const;
const chat = (runId: string) => ({ screen: "conversation", runId }) as const;
const open = (runId: string, arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone(chat(runId), (mac) => {
    arrangeConversations(mac);
    arrange?.(mac);
  });
const section = (name: string) => screen.getByRole("region", { name });
const sheet = () => within(screen.getByRole("dialog"));
const calls = (mac: DemoMac, action: string) =>
  mac.calls.filter((call) => call.action === action).map(({ input }) => input);

describe("the list of conversations", () => {
  it("shows the newest five of every module on All, with their module and status", () => {
    renderDemoPhone(home(null), arrangeConversations);
    expect(rows(section("Conversations"))).toEqual([
      "Plan a week of dinners | Claude · Recipes · 4m | Working",
      "Cups or grams by default? | Codex · Recipes · 3m | Question",
      "Why are photos sideways? | Claude · Photos · 14m | Permission",
      "Untitled conversation | Claude · Shopping · 25m | Failed",
      "Untitled conversation | Claude · Shopping · 31m · on MacBook Pro | Working",
    ]);
    expect(button(/^Conversations/)).toHaveTextContent("5 live");
    tap(within(section("Conversations")).getByRole("button", { name: /^Show more 3 left/ }));
    expect(rows(section("Conversations")).slice(5)).toEqual([
      "Names for the tips page | Claude · Photos · 1h · Active outside Ticketry | Ended",
      "Look into the import crash | Codex · Recipes · 3h | Lost",
      "Merge two shopping lists | Claude · Shopping · 6h | Failed",
    ]);
  });

  it("puts live ones in Now beside tickets, and counts the waiting on the tabs", () => {
    renderDemoPhone(home(null), arrangeConversations);
    expect(rows(section("Now")).slice(0, 4).map((row) => row.split(" | ")[0])).toEqual([
      "Why are photos sideways?", "Add a searchable cookbook picker", "Cups or grams by default?",
      "Check photos load on a slow network",
    ]);
    expect(button(/^All/)).toHaveTextContent("All4");
    expect(button(/^Photos 2 waiting/)).toBeVisible();
    expect(button(/^Recipes 2 waiting/)).toBeVisible();
  });

  it("shows a module its own, between Now and the tickets", () => {
    renderDemoPhone(home("ph"), arrangeConversations);
    expect(rows(section("Conversations")).map((row) => row.split(" | ")[0]))
      .toEqual(["Why are photos sideways?", "Names for the tips page"]);
    expect(screen.getAllByRole("region").map((region) => region.getAttribute("aria-label")).slice(0, 3))
      .toEqual(["Now", "Conversations", "Implement"]);
  });

  it("says when a module has none and offers to start one; All leaves the section out", () => {
    renderDemoPhone(home("ti"));
    expect(within(section("Conversations")).getByText("No conversations here yet.")).toBeVisible();
    expect(within(section("Conversations")).getByRole("button", { name: "New conversation" })).toBeEnabled();
    tap(button(/^All/));
    expect(screen.queryByRole("region", { name: "Conversations" })).toBeNull();
  });

  it("stays folded in every module, also after the app was closed", () => {
    const first = renderDemoPhone(home("ph"), arrangeConversations);
    tap(button(/^Conversations/));
    expect(rows(section("Conversations"))).toEqual([]);
    tap(button(/^Recipes/));
    expect(button(/^Conversations/)).toHaveAttribute("aria-expanded", "false");
    first.unmount();
    renderDemoPhone(home(null), arrangeConversations);
    expect(button(/^Conversations/)).toHaveAttribute("aria-expanded", "false");
    expect(button(/^Conversations/)).toHaveTextContent("5 live");
  });

  it("leaves one of a hidden module to Now", () => {
    renderDemoPhone(home(null), (mac) => mac.change({
      conversations: [demoConversation("c", "Hidden", "question", 1, { moduleId: "gone" })],
    }));
    expect(within(section("Now")).getByText("Hidden")).toBeVisible();
    expect(screen.queryByRole("region", { name: "Conversations" })).toBeNull();
  });
});

describe("one conversation", () => {
  it("opens in the agent's chat, with the person's first message in the open", async () => {
    renderDemoPhone(home("re"), arrangeConversations);
    tap(within(section("Conversations")).getByRole("button", { name: /^Plan a week of dinners/ }));
    expect(await screen.findByText("Plan five dinners that share one shopping list.")).toBeVisible();
    const header = screen.getByRole("banner");
    expect(header).toHaveTextContent("Plan a week of dinnersRecipes · Claude · Working 4m");
    // There is no ticket behind it.
    expect(within(header).getAllByRole("button").map((one) => one.getAttribute("aria-label")))
      .toEqual(["Back", "More actions"]);
  });

  it("keeps an unsent reply for itself, and sends it to its own run", async () => {
    const first = open("c-plan");
    fireEvent.change(screen.getByLabelText("Message Claude"), { target: { value: "Only pasta" } });
    first.unmount();
    const { mac } = open("c-plan");
    expect(screen.getByLabelText("Message Claude")).toHaveValue("Only pasta");
    tap(button("Send"));
    await waitFor(() => expect(calls(mac, "reply")).toEqual([
      { requestId: expect.any(String), runId: "c-plan", text: "Only pasta" },
    ]));
  });

  it("offers the next one that waits after an answer, ticket or conversation", async () => {
    open("c-photo");
    tap(button("Allow once"));
    tap(await screen.findByRole("button", { name: "Next: TKT-949" }));
    expect(await screen.findByRole("button", { name: /^Add a searchable cookbook picker/ })).toBeVisible();
    tap(button(/^Nothing: hide the button/));
    tap(await screen.findByRole("button", { name: "Next: Cups or grams by default?" }));
    expect(await screen.findByLabelText("Type an answer")).toBeVisible();
  });

  it("can be read once it ended, says how, and offers a new one in its module", async () => {
    open("c-crash");
    expect(screen.getByRole("banner")).toHaveTextContent("Recipes · Codex · Lost");
    expect(screen.getByText("Find out why imports crash.")).toBeVisible();
    expect(screen.queryByLabelText("Message Codex")).toBeNull();
    tap(button("New conversation…"));
    expect(sheet().getByRole("button", { name: "Recipes" })).toHaveAttribute("aria-pressed", "true");
  });

  it("says which Mac it runs on when that is not this one", () => {
    open("c-away");
    expect(screen.getByRole("banner")).toHaveTextContent("Untitled conversation");
    expect(screen.getByText("Runs on MacBook Pro. Open it there.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "More actions" })).toBeNull();
    expect(screen.queryByRole("contentinfo")).toBeNull();
    expect(screen.queryByRole("button", { name: /Stop|Rename|Close|Send|Start/ })).toBeNull();
  });

  it("loses its mark once opened, and keeps a mark the Mac did not clear until the next time", async () => {
    const { mac, unmount } = open("c-names", (demo) => demo.failNext("acknowledgeActivity", "No."));
    const marked = () => mac.read().conversations.find(({ id }) => id === "c-names")?.outsideActivity;
    await waitFor(() => expect(calls(mac, "acknowledgeActivity")).toEqual([{ runId: "c-names" }]));
    await act(async () => {});
    expect(marked()).toBe(true);
    unmount();
    const again = open("c-names");
    await waitFor(() => expect(again.mac.read().conversations.some((one) => one.outsideActivity)).toBe(false));
  });

  it.each([
    ["a phone", 390], ["an iPad", SIDEWAYS],
  ])("stays readable on %s when newer ones push it off the list, with nothing left to do to it", async (_, width) => {
    setWindowWidth(width);
    const { mac } = open("c-names");
    expect(await screen.findByText("Find three names for the photo tips page.")).toBeVisible();
    expect(button("More actions")).toBeVisible();
    act(() => mac.change({
      conversations: mac.read().conversations.filter(({ id }) => id !== "c-names"),
    }));
    expect(screen.getByText("Find three names for the photo tips page.")).toBeVisible();
    expect(screen.getByText("Names for the tips page")).toBeVisible();
    expect(screen.queryByRole("button", { name: "More actions" })).toBeNull();
    expect(button("New conversation…")).toBeEnabled();
  });

  it("says so when it is not there any more", () => {
    renderDemoPhone(chat("c-gone"));
    expect(screen.getByText("This conversation is no longer on the list.")).toBeVisible();
  });
});

describe("managing a conversation", () => {
  const actions = (name: string) => {
    tap(button("More actions"));
    tap(sheet().getByRole("button", { name }));
  };

  it("renames it", async () => {
    const { mac } = open("c-plan", (demo) => demo.failNext("renameConversation", "Your Mac could not save this."));
    actions("Rename…");
    const name = screen.getByLabelText("Name");
    expect(name).toHaveValue("Plan a week of dinners");
    expect(sheet().getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(name, { target: { value: "  " } });
    expect(sheet().getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(name, { target: { value: " Five dinners " } });
    tap(sheet().getByRole("button", { name: "Save" }));
    expect(await sheet().findByText("Your Mac could not save this.")).toBeVisible();
    tap(sheet().getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("banner")).toHaveTextContent("Five dinners");
    expect(calls(mac, "renameConversation").at(-1)).toEqual({ runId: "c-plan", title: "Five dinners" });
  });

  it("stops it after a question, and then lists it as ended", async () => {
    const { mac } = open("c-plan");
    actions("Stop agent…");
    expect(sheet().getByText("Stop Claude in “Plan a week of dinners”?")).toBeVisible();
    expect(mac.calls).toEqual([]);
    tap(sheet().getByRole("button", { name: "Stop agent" }));
    expect(await screen.findByText("Stopped by you. Files it changed are still on your Mac.")).toBeVisible();
    expect(screen.getByRole("banner")).toHaveTextContent("Stopped");
    // Over, it can still be put away, and no longer renamed or stopped.
    tap(button("More actions"));
    expect(sheet().getAllByRole("button").map((one) => one.textContent)).toEqual(["Close chat…"]);
  });

  it("closes a live one after saying that its agent stops", async () => {
    renderDemoPhone(home("re"), arrangeConversations);
    tap(within(section("Conversations")).getByRole("button", { name: /^Plan a week of dinners/ }));
    await screen.findByLabelText("Message Claude");
    actions("Close chat…");
    expect(sheet().getByText(/^This stops Claude\..*The chat leaves the list on your Mac too\.$/)).toBeVisible();
    tap(sheet().getByRole("button", { name: "Keep it" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    actions("Close chat…");
    tap(sheet().getByRole("button", { name: "Stop and close" }));
    expect(await screen.findByRole("navigation", { name: "Modules" })).toBeVisible();
    expect(screen.getByText("Chat closed")).toBeVisible();
    expect(screen.queryByText("Plan a week of dinners")).toBeNull();
  });

  it("closes an ended one", async () => {
    const { mac } = open("c-crash");
    actions("Close chat…");
    expect(sheet().getByText("The chat leaves the list on your Mac too.")).toBeVisible();
    tap(sheet().getByRole("button", { name: "Close chat" }));
    await waitFor(() => expect(calls(mac, "closeConversation")).toEqual([{ runId: "c-crash" }]));
    expect(await screen.findByText("Chat closed")).toBeVisible();
  });

  it("is locked while the Mac is offline, and still shows what was known", () => {
    const { mac } = open("c-plan");
    act(() => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
    expect(screen.getByText("Plan five dinners that share one shopping list.")).toBeVisible();
    tap(button("More actions"));
    expect(sheet().getAllByRole("button").every((one) => (one as HTMLButtonElement).disabled)).toBe(true);
  });
});
