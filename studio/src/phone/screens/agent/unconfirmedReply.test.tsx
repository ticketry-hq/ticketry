import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { entries } from "../../demo/demoChats";
import type { DemoMac } from "../../demo/demoMac";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";

const WORDS = "Use the shared hook";
const ON_THE_MAC = "Your Mac has it, but the agent may not yet";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const pass = (ms: number) => act(async () => void await vi.advanceTimersByTimeAsync(ms));
const open = (arrange?: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "agent", ticketId: "t-951" }, arrange);
const holds = (mac: DemoMac) => { mac.holdsReplies = true; };
const ids = (mac: DemoMac) => mac.calls.map(({ input }) => input.requestId);
/** How often the agent got the words. */
const delivered = (mac: DemoMac) =>
  mac.read().chats["run-951"].entries.filter(({ kind, text }) => kind === "person" && text === WORDS).length;

async function send() {
  fireEvent.change(screen.getByLabelText("Message Claude"), { target: { value: WORDS } });
  tap(button("Send"));
  await pass(1);
}

/** Sent to a Mac that took it and could not say more, before the app closed. */
async function sendThenClose(): Promise<string> {
  const first = open(holds);
  await send();
  const [id] = ids(first.mac) as string[];
  cleanup();
  return id;
}

describe("a reply the Mac has taken and not confirmed", () => {
  it("says so, and is called sent, with the next agent offered, only once the agent has it", async () => {
    const { mac } = open(holds);
    await send();
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);
    expect(screen.queryByText("Sent")).toBeNull();
    expect(screen.queryByRole("button", { name: /^(Next|Retry|Edit)/ })).toBeNull();
    await pass(10_000);
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);
    expect(delivered(mac)).toBe(0);

    mac.holdsReplies = false;
    await pass(30_000);
    expect(screen.getByText("Sent")).toBeVisible();
    expect(button(/^Next: /)).toBeVisible();
    expect(screen.getAllByText(WORDS)).toHaveLength(1);
    expect(screen.getByText(WORDS)).not.toHaveTextContent(ON_THE_MAC);
    expect(delivered(mac)).toBe(1);
    expect(new Set(ids(mac)).size).toBe(1);
    const asked = mac.calls.length;
    await pass(120_000);
    expect(mac.calls).toHaveLength(asked);
  });

  it("is still there after a reload, and asks under the same id until it was taken", async () => {
    const id = await sendThenClose();
    const { mac } = open(holds);
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);
    expect(screen.queryByRole("button", { name: /^(Retry|Edit)/ })).toBeNull();
    await pass(5_000);
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);
    mac.holdsReplies = false;
    await pass(30_000);
    expect(delivered(mac)).toBe(1);
    expect(screen.getAllByText(WORDS)).toHaveLength(1);
    expect(new Set(ids(mac))).toEqual(new Set([id]));
  });

  it("can be tried again or changed when it was turned down after a reload", async () => {
    const id = await sendThenClose();
    const { mac } = open((demo) =>
      demo.failNext("reply", "The agent did not take this message.", { spent: true }));
    await pass(5_000);
    expect(screen.getByText("The agent did not take this message.")).toBeVisible();
    expect(button("Edit")).toBeEnabled();
    expect(ids(mac)).toEqual([id]);
    tap(button("Retry"));
    await pass(60_000);
    expect(ids(mac)).toHaveLength(2);
    expect(ids(mac)[1]).not.toBe(id);
    expect(delivered(mac)).toBe(1);
    expect(screen.getAllByText(WORDS)).toHaveLength(1);
  });

  it("is sent when the chat shows it, without asking on", async () => {
    const { mac } = open(holds);
    await send();
    act(() => mac.append("run-951", entries("theirs", [["person", WORDS]])));
    expect(screen.getAllByText(WORDS)).toHaveLength(1);
    expect(screen.getByText("Sent")).toBeVisible();
    await pass(60_000);
    expect(mac.calls).toHaveLength(1);
  });

  it("waits quietly while the Mac is away or cannot say, and asks again when it is back", async () => {
    const { mac } = open(holds);
    await send();
    act(() => mac.change({ connection: { state: "offline", since: new Date().toISOString() } }));
    await pass(120_000);
    expect(mac.calls).toHaveLength(1);
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);

    mac.failNext("reply", "Your Mac did not answer.");
    act(() => mac.change({ connection: { state: "live" } }));
    await pass(3_000);
    expect(mac.calls).toHaveLength(2);
    expect(screen.queryByText("Your Mac did not answer.")).toBeNull();
    expect(screen.getByText(WORDS)).toHaveTextContent(ON_THE_MAC);
    mac.holdsReplies = false;
    await pass(30_000);
    expect(delivered(mac)).toBe(1);
  });

  it("asks less and less often, and not while nobody looks", async () => {
    const { mac } = open(holds);
    await send();
    await pass(10 * 60_000);
    const asked = mac.calls.length;
    expect(asked).toBeGreaterThan(10);
    expect(asked).toBeLessThan(30);

    const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await pass(10 * 60_000);
    expect(mac.calls).toHaveLength(asked);
    hidden.mockRestore();
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await pass(3_000);
    expect(mac.calls).toHaveLength(asked + 1);
  });
});
