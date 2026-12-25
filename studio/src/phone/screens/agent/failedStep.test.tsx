import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DEMO_CHATS, entries } from "../../demo/demoChats";
import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, rows, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";

beforeEach(() => localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

/** The one whose last step failed. */
const ID = "c-import";
const open = (arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "conversation", runId: ID }, (mac) => {
    arrangeConversations(mac);
    arrange?.(mac);
  });
const box = () => screen.getByLabelText("Message Claude");
const say = (text: string) => {
  fireEvent.change(box(), { target: { value: text } });
  tap(button("Send"));
};
const sheet = () => within(screen.getByRole("dialog"));
const choose = (name: string) => {
  tap(button("More actions"));
  tap(sheet().getByRole("button", { name }));
};
const calls = (mac: DemoMac, action: string) =>
  mac.calls.filter((call) => call.action === action).map(({ input }) => input);
const PROBLEM = "The agent ran into a problem. Open this chat on your Mac to see more.";

describe("a conversation whose last step failed", () => {
  it("shows why, goes on in the same chat, and is over only once it is stopped", async () => {
    const { mac } = open();
    expect(screen.getByRole("banner")).toHaveTextContent("Failed");
    expect(screen.getByText(/^Claude was overloaded/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "New conversation…" })).toBeNull();

    say("Try it again");
    await waitFor(() => expect(calls(mac, "reply")).toEqual([
      { requestId: expect.any(String), runId: ID, text: "Try it again" },
    ]));
    await waitFor(() => expect(screen.getByRole("banner")).toHaveTextContent("Working"));
    expect(box()).toBeEnabled();

    choose("Stop agent…");
    tap(sheet().getByRole("button", { name: "Stop agent" }));
    expect(await screen.findByText(/^Stopped by you\./)).toBeVisible();
    expect(screen.queryByLabelText("Message Claude")).toBeNull();
    expect(button("New conversation…")).toBeEnabled();
    expect(calls(mac, "startConversation")).toEqual([]);
  });

  it("is stopped, not cleared, and then no longer renamed", async () => {
    const { mac } = open();
    tap(button("More actions"));
    expect(sheet().getAllByRole("button").map((one) => one.textContent))
      .toEqual(["Rename…", "Stop agent…", "Close chat…"]);
    tap(sheet().getByRole("button", { name: "Stop agent…" }));
    expect(sheet().getByText("Stop Claude in “Untitled conversation”?")).toBeVisible();
    tap(sheet().getByRole("button", { name: "Stop agent" }));
    expect(await screen.findByText("Agent stopped")).toBeVisible();
    expect(calls(mac, "stop")).toEqual([{ runId: ID }]);
    tap(button("More actions"));
    expect(sheet().getAllByRole("button").map((one) => one.textContent)).toEqual(["Close chat…"]);
  });

  it("is closed only after saying that its agent stops", async () => {
    const { mac } = open();
    choose("Close chat…");
    expect(sheet().getByText(/^This stops Claude\./)).toBeVisible();
    tap(sheet().getByRole("button", { name: "Stop and close" }));
    await waitFor(() => expect(calls(mac, "closeConversation")).toEqual([{ runId: ID }]));
  });

  it("does not warn of a stop once it was stopped here, before the board has heard of it", async () => {
    const { mac } = open();
    const failed = mac.read().conversations;
    choose("Stop agent…");
    tap(sheet().getByRole("button", { name: "Stop agent" }));
    await screen.findByText(/^Stopped by you\./);
    act(() => mac.change({ conversations: failed }));
    choose("Close chat…");
    expect(sheet().getByText("The chat leaves the list on your Mac too.")).toBeVisible();
    expect(sheet().getByRole("button", { name: "Close chat" })).toBeEnabled();
  });

  it("still takes an answer to what it asks", async () => {
    const { mac } = open((demo) => demo.setChat(ID, DEMO_CHATS.permission()));
    tap(button("Allow once"));
    await waitFor(() => expect(calls(mac, "answer")).toMatchObject([{ runId: ID, answer: { decision: "accept" } }]));
  });

  it("is over when it ended with the failure", () => {
    const { mac } = open();
    act(() => mac.change({
      conversations: mac.read().conversations.map((one) => one.id === ID ? { ...one, ended: "failed" } : one),
    }));
    expect(screen.getByRole("banner")).toHaveTextContent("Failed");
    expect(screen.queryByLabelText("Message Claude")).toBeNull();
    expect(button("New conversation…")).toBeEnabled();
  });

  it("says so in words when the chat itself does not, also after an older problem", async () => {
    const { mac } = open((demo) => {
      demo.setChat(ID, { ...DEMO_CHATS.failed(), entries: entries("old", [
        ["error", "An older problem."], ["person", "Try it again"], ["activity", "Read IMPORT.md"],
      ]) });
    });
    expect(screen.getByText(PROBLEM)).toBeVisible();
    // The Mac's chat is ahead of its board: the agent is at work again.
    act(() => mac.append(ID, [], { working: true }));
    expect(screen.queryByText(PROBLEM)).toBeNull();
  });

  it("does not repeat a problem the chat shows above a message that waits", () => {
    open((demo) => demo.append(ID, [{ ...entries("next", [["person", "Go on"]])[0]!, status: "running" }]));
    expect(screen.getByText(/^Claude was overloaded/)).toBeVisible();
    expect(screen.queryByText(PROBLEM)).toBeNull();
  });

  it("stands in Now as failed, among the live ones, and is not counted as waiting", () => {
    renderDemoPhone({ screen: "home", moduleId: "sh" }, arrangeConversations);
    const now = rows(screen.getByRole("region", { name: "Now" }));
    expect(now).toContain("Untitled conversation | Claude · 25m | Failed");
    expect(button(/^Conversations/)).toHaveTextContent("2 live");
    expect(screen.queryByRole("button", { name: /^Shopping \d+ waiting/ })).toBeNull();
  });

  it("has the same reply box, name and actions on an iPad", async () => {
    setWindowWidth(SIDEWAYS);
    open();
    expect(await screen.findByRole("button", { name: "Rename" })).toBeEnabled();
    expect(box()).toBeEnabled();
    choose("Close chat…");
    expect(sheet().getByRole("button", { name: "Stop and close" })).toBeEnabled();
  });
});

it("a ticket's failed agent still takes no reply and offers another start", () => {
  renderDemoPhone({ screen: "agent", ticketId: "t-721" });
  expect(screen.queryByLabelText("Message Codex")).toBeNull();
  expect(button("Start again…")).toBeEnabled();
  tap(button("More actions"));
  expect(sheet().getByRole("button", { name: "Clear failed agent…" })).toBeEnabled();
});
