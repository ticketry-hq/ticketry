import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DEMO_CHATS, entries } from "../../demo/demoChats";
import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import type { ConversationEntry } from "../../link/runConversation";
import { createUnsentText } from "../../parts/unsentText";

beforeEach(() => localStorage.clear());

const ID = "c-plan";
const WORDS = "Continue";
const NO_ANSWER = "Your Mac did not answer.";

const said = (id: string, at: string | null = null): ConversationEntry =>
  ({ ...entries(id, [["person", WORDS]])[0]!, at });
const worked = (id: string, steps = 1) =>
  entries(id, Array.from({ length: steps }, (_, at) => ["activity", `Step ${id} ${at}`]));
/** A chat in which the person said it once already. */
const HISTORY = [
  ...entries("start", [["person", "Plan the week"], ["agent", "Shall I go on?"]]), said("old"), ...worked("a"),
];
const chat = (lines: readonly ConversationEntry[], truncated = false) =>
  ({ ...DEMO_CHATS.working(), entries: lines, truncated });

const open = (arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "conversation", runId: ID }, (mac) => {
    arrangeConversations(mac);
    mac.setChat(ID, chat(HISTORY));
    arrange?.(mac);
  });
const unread = (mac: DemoMac) => mac.change({ unreadChats: { [ID]: { status: "loading" } } });
const arrives = (mac: DemoMac) => act(() => mac.change({ unreadChats: {} }));
const shows = (mac: DemoMac, lines: readonly ConversationEntry[], truncated = false) =>
  act(() => mac.setChat(ID, chat(lines, truncated)));
const ids = (mac: DemoMac) => mac.calls.map(({ input }) => input.requestId);

const send = () => {
  fireEvent.change(screen.getByLabelText("Message Claude"), { target: { value: WORDS } });
  tap(button("Send"));
};
async function failToSend(mac: DemoMac, over = {}) {
  const before = screen.queryAllByText(NO_ANSWER).length;
  mac.failNext("reply", NO_ANSWER, over);
  send();
  await waitFor(() => expect(screen.getAllByText(NO_ANSWER)).toHaveLength(before + 1));
}
const failed = () => screen.queryAllByRole("button", { name: "Retry" }).length;
const copies = () => screen.queryAllByText(WORDS).length;

describe("a failed reply with the words of an older message", () => {
  it("keeps Retry and Edit when it was sent before the chat was read", async () => {
    const { mac } = open(unread);
    await failToSend(mac);
    arrives(mac);
    expect(copies()).toBe(2);
    expect(screen.getByText(NO_ANSWER)).toBeVisible();
    expect(button("Edit")).toBeEnabled();

    tap(button("Retry"));
    await waitFor(() => expect(failed()).toBe(0));
    await waitFor(() => expect(copies()).toBe(2));
    screen.getAllByText(WORDS).forEach((one) => expect(one).not.toHaveTextContent(/Sending|Sent/));
    expect(new Set(ids(mac)).size).toBe(1);
  });

  it("keeps them when the send fails only after the chat came, and after a reload", async () => {
    const { mac } = open(unread);
    let answer = (_: Awaited<ReturnType<typeof mac.actions.reply>>) => {};
    vi.spyOn(mac.actions, "reply").mockReturnValue(new Promise((resolve) => { answer = resolve; }));
    send();
    arrives(mac);
    expect(copies()).toBe(2);
    await act(async () => answer({ ok: false, message: NO_ANSWER }));
    expect(failed()).toBe(1);
    cleanup();

    open();
    expect(copies()).toBe(2);
    expect(failed()).toBe(1);
  });

  it("can be put back in the box once the chat is there", async () => {
    const { mac } = open(unread);
    await failToSend(mac);
    arrives(mac);
    tap(button("Edit"));
    expect(screen.getByLabelText("Message Claude")).toHaveValue(WORDS);
    expect(copies()).toBe(2); // The old one, and the box.
  });

  it("goes when the chat shows it after what was there", async () => {
    const { mac } = open();
    await failToSend(mac);
    expect(failed()).toBe(1);
    shows(mac, [...HISTORY, ...worked("b"), said("new")]);
    expect(failed()).toBe(0);
    expect(copies()).toBe(2);
  });

  it("stays when the line it was sent after is gone, until the chat shows a new one", async () => {
    const { mac } = open();
    await failToSend(mac);
    const later = [said("old"), ...worked("b", 199)];
    shows(mac, later, true);
    expect(failed()).toBe(1);
    expect(copies()).toBe(2);
    cleanup();

    const again = open((demo) => demo.setChat(ID, chat(later, true)));
    expect(failed()).toBe(1);
    shows(again.mac, [...later.slice(1), said("new")], true);
    expect(failed()).toBe(0);
    expect(copies()).toBe(1);
  });

  it("stays beside a waiting message with the same words, before and after that is delivered", async () => {
    const waits = { ...said("queued"), status: "running" } as const;
    const { mac } = open((demo) => demo.setChat(ID, chat([...HISTORY, waits])));
    await failToSend(mac);
    shows(mac, [...HISTORY, ...worked("b"), waits]);
    expect(failed()).toBe(1);
    shows(mac, [...HISTORY, ...worked("b"), said("queued"), ...worked("c")]);
    expect(failed()).toBe(1);
  });

  it("is not taken for one the Mac had long before, which this phone had not read", async () => {
    const { mac } = open();
    await failToSend(mac);
    const minutesAgo = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();
    shows(mac, [...HISTORY, said("on-the-mac", minutesAgo(10)), ...worked("b")]);
    expect(failed()).toBe(1);
    shows(mac, [...HISTORY, said("on-the-mac", minutesAgo(10)), ...worked("b"), said("new", minutesAgo(0))]);
    expect(failed()).toBe(0);
  });

  it("is judged by the line it was sent after when an earlier version of the app kept it", () => {
    const keep = (after: string) => createUnsentText("demo").update(() => ({
      outgoing: [{
        requestId: "kept", runId: ID, ticketId: null, text: WORDS, status: "failed", problem: NO_ANSWER, after,
      }],
    }));
    keep("not-there-any-more");
    open();
    expect(failed()).toBe(1);
    expect(copies()).toBe(2);
    cleanup();

    keep("start-1");
    open();
    expect(failed()).toBe(0);
    expect(copies()).toBe(1);
  });

  it("is not taken for an answer to a question", async () => {
    const { mac } = open();
    await failToSend(mac);
    shows(mac, [...HISTORY, ...entries("answer", [["person", WORDS, "Go on or stop?"]])]);
    expect(failed()).toBe(1);
  });

  it("stays when the Mac turned it down, whatever else is said there", async () => {
    const { mac } = open();
    await failToSend(mac, { spent: true });
    shows(mac, [...HISTORY, said("on-the-mac")]);
    expect(failed()).toBe(1);
    cleanup();

    const again = open((demo) => demo.setChat(ID, chat([...HISTORY, said("on-the-mac")])));
    expect(failed()).toBe(1);
    // The next try is a new message, and what is there by now is not it.
    await act(async () => again.mac.failNext("reply", NO_ANSWER));
    tap(button("Retry"));
    await waitFor(() => expect(again.mac.calls).toHaveLength(1));
    await waitFor(() => expect(failed()).toBe(1));
  });
});

describe("several replies with the same words", () => {
  it("are not all cleared by one new message", async () => {
    const { mac } = open();
    await failToSend(mac);
    await failToSend(mac);
    expect(failed()).toBe(2);
    // Which of the two this is, only the Mac knows.
    shows(mac, [...HISTORY, said("new-1")]);
    expect(failed()).toBe(2);
    shows(mac, [...HISTORY, said("new-1"), said("new-2")]);
    expect(failed()).toBe(0);
    expect(copies()).toBe(3);
  });

  it("leave the failed one there when the other was sent", async () => {
    const { mac } = open();
    await failToSend(mac);
    send();
    await waitFor(() => expect(mac.calls).toHaveLength(2));
    await waitFor(() => expect(screen.queryByText(/Sending|^Sent$/, { selector: ".delivery" })).toBeNull());
    expect(failed()).toBe(1);
    expect(copies()).toBe(3);
    // More of the chat does not make the sent one count again.
    act(() => mac.append(ID, worked("b")));
    expect(failed()).toBe(1);

    tap(button("Retry"));
    await waitFor(() => expect(failed()).toBe(0));
    await waitFor(() => expect(copies()).toBe(3));
  });

  it("leave the failed one there when neither was sent into a chat that was read", async () => {
    const { mac } = open(unread);
    await failToSend(mac);
    send();
    await waitFor(() => expect(mac.calls).toHaveLength(2));
    await screen.findByText("Sent", { selector: ".delivery" });
    arrives(mac);
    await waitFor(() => expect(screen.queryByText("Sent", { selector: ".delivery" })).toBeNull());
    expect(failed()).toBe(1);
    expect(copies()).toBe(3);
  });
});

describe("a reply that went by an old message", () => {
  it("does not let its own, once the chat shows it, clear another failed one", async () => {
    const { mac } = open(unread);
    await failToSend(mac);
    arrives(mac);
    await failToSend(mac);
    vi.spyOn(mac.actions, "reply").mockResolvedValue({ ok: true, value: { confirmed: true } });
    tap(screen.getAllByRole("button", { name: "Retry" })[0]!);
    await waitFor(() => expect(failed()).toBe(1));
    shows(mac, [...HISTORY, said("own")]);
    expect(failed()).toBe(1);
    expect(copies()).toBe(3);
  });
});

describe("a reply the Mac confirmed before the chat was read", () => {
  it("is in the chat once, not beside itself", async () => {
    const { mac } = open(unread);
    send();
    await screen.findByText("Sent", { selector: ".delivery" });
    expect(copies()).toBe(1);
    arrives(mac);
    expect(copies()).toBe(2);
    screen.getAllByText(WORDS).forEach((one) => expect(one).not.toHaveTextContent("Sent"));
  });
});
