import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { arrangeSeveralChats } from "../../demo/pad/ticketScenarios";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";

beforeEach(() => localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

const WORDS = "Also count the leftovers";
const NO_ANSWER = "Your Mac did not answer.";
const TO_NEW = "Use in a new conversation";
const TO_NEXT = "Keep for the next agent";

const openConversation = (arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "conversation", runId: "c-plan" }, (mac) => {
    arrangeConversations(mac);
    arrange?.(mac);
  });
const openTicket = (arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "agent", ticketId: "t-951" }, arrange);
const ended = (mac: DemoMac) => mac.change({
  conversations: mac.read().conversations.map((one) => one.id === "c-plan" ? { ...one, ended: "ended" } : one),
});
const endsOnTheMac = (mac: DemoMac) => act(() => ended(mac));
const ticketRunIsGone = (mac: DemoMac) => mac.change({ runs: new Map() });

const box = () => screen.getByLabelText("Message Claude");
const write = (text: string) => fireEvent.change(box(), { target: { value: text } });
async function failReply(mac: DemoMac, text = WORDS) {
  mac.failNext("reply", NO_ANSWER);
  write(text);
  tap(button("Send"));
  await waitFor(() => expect(screen.getByText(text)).toBeVisible());
  await screen.findAllByText(NO_ANSWER);
}
const sheet = () => within(screen.getByRole("dialog", { name: "New conversation" }));
const firstMessage = () => sheet().getByLabelText("First message");
const calls = (mac: DemoMac, action: string) =>
  mac.calls.filter((call) => call.action === action).map(({ input }) => input);
const noDeadEnds = () =>
  expect(screen.queryByRole("button", { name: /^(Retry|Edit|Send)$/ })).toBeNull();

describe("words a conversation did not get before it ended", () => {
  it("move from a failed reply into a new conversation in the same module", async () => {
    const { mac } = openConversation();
    await failReply(mac);
    expect(button("Retry")).toBeEnabled();
    endsOnTheMac(mac);
    expect(screen.getByText(WORDS)).toBeVisible();
    expect(screen.getByText(NO_ANSWER)).toBeVisible();
    noDeadEnds();

    tap(button(TO_NEW));
    expect(firstMessage()).toHaveValue(WORDS);
    expect(sheet().getByRole("button", { name: "Recipes" })).toHaveAttribute("aria-pressed", "true");
    tap(sheet().getByRole("button", { name: "Start" }));
    await waitFor(() => expect(calls(mac, "startConversation")).toEqual([
      { requestId: expect.any(String), moduleId: "re", agent: null, text: WORDS },
    ]));
    expect(calls(mac, "reply")).toHaveLength(1);
  });

  it("are still there after a stop from here and a reload, and after they were moved", async () => {
    const { mac } = openConversation();
    await failReply(mac);
    tap(button("More actions"));
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop agent…" }));
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop agent" }));
    await screen.findByText(/^Stopped by you\./);
    noDeadEnds();
    cleanup();

    openConversation(ended);
    expect(screen.getByText(WORDS)).toBeVisible();
    noDeadEnds();
    tap(button(TO_NEW));
    cleanup();

    openConversation(ended);
    expect(screen.queryByText(WORDS)).toBeNull();
    tap(button("New conversation…"));
    expect(firstMessage()).toHaveValue(WORDS);
  });

  it("do not promise a Retry when the app closed before the Mac answered", () => {
    const first = openConversation();
    vi.spyOn(first.mac.actions, "reply").mockReturnValue(new Promise(() => {}));
    write(WORDS);
    tap(button("Send"));
    cleanup();
    openConversation(ended);
    expect(screen.getByText(/It may have arrived/)).toBeVisible();
    expect(screen.queryByText(/Retry/)).toBeNull();
  });

  it("join an unfinished new conversation, which then is another request", async () => {
    const { mac } = openConversation((demo) => demo.failNext("startConversation", NO_ANSWER));
    await failReply(mac);
    endsOnTheMac(mac);
    tap(button("New conversation…"));
    fireEvent.change(firstMessage(), { target: { value: "What is in season?" } });
    tap(sheet().getByRole("button", { name: "Start" }));
    await sheet().findByText(NO_ANSWER);
    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    tap(button(TO_NEW));
    expect(firstMessage()).toHaveValue(`What is in season?\n${WORDS}`);
    tap(sheet().getByRole("button", { name: "Start" }));
    await waitFor(() => expect(calls(mac, "startConversation")).toHaveLength(2));
    const [before, after] = calls(mac, "startConversation");
    expect(after).toMatchObject({ text: `What is in season?\n${WORDS}`, moduleId: "re" });
    expect(after!.requestId).not.toBe(before!.requestId);
  });

  it("stay in the order they were written when moved one by one", async () => {
    const { mac } = openConversation();
    await failReply(mac, "First");
    await failReply(mac, "Second");
    write("Third");
    endsOnTheMac(mac);
    for (let left = 3; left > 0; left -= 1) {
      const moves = screen.getAllByRole("button", { name: TO_NEW, hidden: true });
      expect(moves).toHaveLength(left);
      tap(moves[0]!);
      expect(sheet().getByLabelText("First message")).toBeVisible();
      fireEvent.keyDown(document.body, { key: "Escape" });
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    }
    tap(button("New conversation…"));
    expect(firstMessage()).toHaveValue("First\nSecond\nThird");
  });

  it("include what was still in the box", () => {
    const { mac } = openConversation();
    write("Half a thought");
    endsOnTheMac(mac);
    expect(screen.getByText("Half a thought")).toBeVisible();
    expect(screen.getByText("You had not sent this.")).toBeVisible();
    tap(button(TO_NEW));
    expect(firstMessage()).toHaveValue("Half a thought");
    expect(screen.queryByText("You had not sent this.")).toBeNull();
  });

  it("include a reply the Mac turned down only after the end", async () => {
    vi.useFakeTimers();
    try {
      const { mac } = openConversation((demo) => { demo.holdsReplies = true; });
      write(WORDS);
      tap(button("Send"));
      await act(async () => void await vi.advanceTimersByTimeAsync(1));
      endsOnTheMac(mac);
      expect(screen.getByText(WORDS)).toHaveTextContent("Your Mac has it, but the agent may not yet");
      expect(screen.queryByRole("button", { name: TO_NEW })).toBeNull();
      mac.failNext("reply", "The agent did not take this message.", { spent: true });
      await act(async () => void await vi.advanceTimersByTimeAsync(5_000));
      expect(screen.getByText("The agent did not take this message.")).toBeVisible();
      noDeadEnds();
      expect(button(TO_NEW)).toBeEnabled();
    } finally {
      vi.useRealTimers();
    }
  });

  it("can be read and copied while the Mac is away, when no conversation can start", async () => {
    const { mac } = openConversation();
    await failReply(mac);
    endsOnTheMac(mac);
    act(() => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
    expect(button(TO_NEW)).toBeDisabled();
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
    tap(button("Copy"));
    expect(await screen.findByRole("button", { name: "Copied" })).toBeVisible();
    expect(writeText).toHaveBeenCalledWith(WORDS);
  });

  it("are selected to copy by hand when the clipboard refuses", async () => {
    const { mac } = openConversation();
    await failReply(mac);
    endsOnTheMac(mac);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: undefined }));
    tap(button("Copy"));
    expect(await screen.findByText("Could not copy. The words are selected: copy them yourself.")).toBeVisible();
    expect(window.getSelection()?.toString()).toBe(WORDS);
  });

  it("move the same way on an iPad", async () => {
    setWindowWidth(SIDEWAYS);
    const { mac } = openConversation();
    await screen.findByRole("button", { name: "Rename" });
    await failReply(mac);
    endsOnTheMac(mac);
    noDeadEnds();
    tap(button(TO_NEW));
    expect(firstMessage()).toHaveValue(WORDS);
    expect(sheet().getByRole("button", { name: "Recipes" })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("words a ticket's agent did not get before it ended", () => {
  const startAgain = async (name: RegExp) => {
    tap(button(name));
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Start Claude" }));
    await screen.findByLabelText("Message Claude");
  };

  it("are kept for the next agent, in its reply box and not sent", async () => {
    const { mac } = openTicket();
    await failReply(mac);
    act(() => ticketRunIsGone(mac));
    noDeadEnds();
    tap(button(TO_NEXT));
    expect(screen.getByText("Not sent. The next agent you start here gets it in its reply box.")).toBeVisible();
    await startAgain(/^Start again/);
    expect(box()).toHaveValue(WORDS);
    expect(calls(mac, "reply")).toHaveLength(1);
  });

  it("are on its agent screen after a reload, when no run is left to show", async () => {
    const first = openTicket();
    await failReply(first.mac);
    write("And the footer");
    cleanup();
    openTicket(ticketRunIsGone);
    expect(screen.getByText("No agent is running on this ticket.")).toBeVisible();
    expect(screen.getByText(WORDS)).toBeVisible();
    expect(screen.getByText("And the footer")).toBeVisible();
    noDeadEnds();
    tap(button(TO_NEXT));
    await startAgain(/^Start…/);
    expect(box()).toHaveValue(`${WORDS}\nAnd the footer`);
  });

  it("can only be copied while another agent goes on beside it", async () => {
    setWindowWidth(SIDEWAYS);
    const { mac } = renderDemoPhone({ screen: "agent", ticketId: "t-951", runId: "run-951" }, arrangeSeveralChats);
    await screen.findByLabelText("Message Claude");
    await failReply(mac);
    await act(async () => void await mac.actions.stop({ runId: "run-951" }));
    await waitFor(() => expect(screen.queryByLabelText("Message Claude")).toBeNull());
    expect(screen.getByText(WORDS)).toBeVisible();
    noDeadEnds();
    expect(screen.queryByRole("button", { name: TO_NEXT })).toBeNull();
    expect(button("Copy")).toBeEnabled();
  });
});
