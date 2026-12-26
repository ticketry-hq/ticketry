import { act, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LivePhoneData } from "../../data/LivePhoneData";
import { FakeMac, SAMPLE_MAC } from "../../data/testing/fakePhoneLink";
import { sampleConversationRow } from "../../data/testing/sampleRun";
import { entries } from "../../demo/demoChats";
import { arrangeConversations } from "../../demo/demoConversations";
import type { DemoMac } from "../../demo/demoMac";
import { arrangeEarlierRuns } from "../../demo/pad/ticketScenarios";
import { button, renderDemoPhone, tap } from "../../demo/renderDemoPhone";
import { setWindowWidth, SIDEWAYS } from "../../demo/windowWidth";
import { PhoneLinkError } from "../../link/phoneLink";
import { placeInHistory } from "../../navigation/usePhoneNavigation";
import { PhoneShell } from "../PhoneShell";

beforeEach(() => localStorage.clear());
afterEach(() => vi.unstubAllGlobals());

const ENDED = "This agent has ended. Files it changed are still on your Mac.";
const STOPPED = "Stopped by you. Files it changed are still on your Mac.";
const LOADING = "Loading the chat…";
const AWAY = "Agent output stays on your Mac. It will show here when the Mac is back.";
const FAILED = /^The chat did not load\. Your Mac did not answer\./;
const FIRST_WORDS = "Find three names for the photo tips page.";

const unread = (runId: string, over: "loading" | "failed") => ({
  unreadChats: {
    [runId]: over === "loading"
      ? { status: over }
      : { status: over, message: "Your Mac did not answer." },
  },
});
const openEnded = (arrange: (mac: DemoMac) => void) =>
  renderDemoPhone({ screen: "conversation", runId: "c-names" }, (mac) => {
    arrangeConversations(mac);
    arrange(mac);
  });
const offline = { connection: { state: "offline", since: new Date().toISOString() } } as const;
const newConversationIn = (module: string) => {
  tap(button("New conversation…"));
  expect(within(screen.getByRole("dialog", { name: "New conversation" })).getByRole("button", { name: module }))
    .toHaveAttribute("aria-pressed", "true");
};

describe("a conversation that was never read here before it ended", () => {
  it("says that it is loading beside its end, and then only its end", () => {
    const { mac } = openEnded((demo) => demo.change(unread("c-names", "loading")));
    expect(screen.getByText(LOADING)).toBeVisible();
    expect(screen.getByText(ENDED)).toBeVisible();
    act(() => mac.change({ unreadChats: {} }));
    expect(screen.getByText(FIRST_WORDS)).toBeVisible();
    expect(screen.queryByText(LOADING)).toBeNull();
    expect(screen.getByText(ENDED)).toBeVisible();
    newConversationIn("Photos");
  });

  it("says why while the Mac is offline, and shows it once the Mac is back", () => {
    const { mac } = openEnded((demo) => demo.change(offline));
    expect(screen.getByText(AWAY)).toBeVisible();
    expect(screen.getByText(ENDED)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(button("New conversation…")).toBeDisabled();
    act(() => mac.change({ connection: { state: "live" } }));
    expect(screen.getByText(FIRST_WORDS)).toBeVisible();
    expect(screen.queryByText(AWAY)).toBeNull();
    // Now it is on this phone, also without the Mac.
    act(() => mac.change(offline));
    expect(screen.getByText(FIRST_WORDS)).toBeVisible();
    expect(screen.queryByText(AWAY)).toBeNull();
  });

  it("offers another try and a new conversation on an iPad too", async () => {
    setWindowWidth(SIDEWAYS);
    openEnded((demo) => demo.change(unread("c-names", "failed")));
    expect(await screen.findByRole("alert")).toHaveTextContent(FAILED);
    expect(screen.getByText(ENDED)).toBeVisible();
    tap(button("Try again"));
    expect(await screen.findByText(FIRST_WORDS)).toBeVisible();
    newConversationIn("Photos");
  });
});

describe("a ticket's chat that was never read here before it was over", () => {
  it("says so beside its end when it ended while on screen", async () => {
    const { mac } = renderDemoPhone({ screen: "agent", ticketId: "t-951" }, (demo) =>
      demo.change(unread("run-951", "failed")));
    act(() => mac.change({ runs: new Map() }));
    expect(screen.getByRole("alert")).toHaveTextContent(FAILED);
    expect(screen.getByText(ENDED)).toBeVisible();
    expect(button("Start again…")).toBeEnabled();
    tap(button("Try again"));
    expect(await screen.findByText(/Ran bun run test tabs/)).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText(ENDED)).toBeVisible();
  });

  it("says so beside a stop from here", async () => {
    renderDemoPhone({ screen: "agent", ticketId: "t-951" }, (demo) => demo.change(unread("run-951", "failed")));
    tap(button("Stop agent"));
    tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop agent" }));
    expect(await screen.findByText(STOPPED)).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent(FAILED);
    tap(button("Try again"));
    expect(await screen.findByText(/Ran bun run test tabs/)).toBeVisible();
    expect(screen.getByText(STOPPED)).toBeVisible();
  });

  it("says so in an iPad's earlier chat", async () => {
    setWindowWidth(SIDEWAYS);
    renderDemoPhone({ screen: "agent", ticketId: "t-803", runId: "old-chat" }, (demo) => {
      arrangeEarlierRuns(demo);
      demo.change(unread("old-chat", "failed"));
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(FAILED);
    expect(screen.getByText(ENDED)).toBeVisible();
    tap(button("Try again"));
    expect(await screen.findByText(/41 of 42 lists match/)).toBeVisible();
  });
});

/** The real app and its real reads, over a link whose Mac the test plays. */
describe("an ended conversation over the phone link", () => {
  const SAID = "Which aisle comes first?";
  const chat = {
    sequence: 1, working: false, truncated: false, request: null, entries: entries("said", [["person", SAID]]),
  };
  const refuse = (reason: string) => () => { throw new PhoneLinkError("refused", "", reason); };
  const NOT_RUNNING =
    /^The chat did not load\. Chat is not running on your Mac\. Open Ticketry there and turn it on\./;

  async function openLive(onGet: FakeMac["onGet"]): Promise<FakeMac> {
    const mac = new FakeMac();
    mac.conversations = [sampleConversationRow("talk", { ended_at: "2026-08-22T10:30:00Z", end_kind: "exited" })];
    mac.onGet = onGet;
    placeInHistory({ screen: "conversation", runId: "talk" });
    render(
      <LivePhoneData link={mac.link} mac={SAMPLE_MAC} onRemoved={() => {}}>
        <PhoneShell onDisconnected={() => {}} />
      </LivePhoneData>,
    );
    await answers(mac);
    await screen.findByText(ENDED);
    return mac;
  }
  /** The live stream opens and has nothing new to say. */
  async function answers(mac: FakeMac): Promise<void> {
    await waitFor(() => expect(mac.streams.at(-1)?.closed).toBe(false));
    await act(async () => {
      mac.stream.snapshot();
      mac.stream.caughtUp();
    });
  }

  it("is read again with Try again, at once, and as often as it takes", async () => {
    const mac = await openLive(refuse("chat_host_unavailable"));
    expect(await screen.findByRole("alert")).toHaveTextContent(NOT_RUNNING);
    expect(screen.getByText(ENDED)).toBeVisible();

    const before = mac.gets.length;
    tap(button("Try again"));
    await waitFor(() => expect(mac.gets.length).toBeGreaterThan(before), { timeout: 500 });
    expect(screen.getByRole("alert")).toHaveTextContent(NOT_RUNNING);

    mac.onGet = () => chat;
    tap(button("Try again"));
    // Well before the next read is due by itself.
    expect(await screen.findByText(SAID, {}, { timeout: 500 })).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText(ENDED)).toBeVisible();
    newConversationIn("Phone");
  });

  it("keeps what was read when a later read fails", async () => {
    const mac = await openLive(() => chat);
    expect(await screen.findByText(SAID)).toBeVisible();
    mac.onGet = refuse("chat_host_unavailable");
    const before = mac.gets.length;
    // Back in view, the chat is read again.
    act(() => void document.dispatchEvent(new Event("visibilitychange")));
    await waitFor(() => expect(mac.gets.length).toBeGreaterThan(before));
    await act(async () => {});
    expect(screen.getByText(SAID)).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText(ENDED)).toBeVisible();
  });

  it("is read by itself once the Mac is back", async () => {
    const mac = await openLive(refuse("chat_host_unavailable"));
    await screen.findByRole("alert");
    mac.failure = new PhoneLinkError("unreachable", "");
    act(() => mac.stream.end());
    expect(await screen.findByText(AWAY, {}, { timeout: 4_500 })).toBeVisible();
    expect(screen.getByText(ENDED)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();

    mac.failure = null;
    mac.onGet = () => chat;
    act(() => void window.dispatchEvent(new Event("online")));
    await answers(mac);
    expect(await screen.findByText(SAID)).toBeVisible();
    expect(screen.queryByText(AWAY)).toBeNull();
    expect(screen.getByText(ENDED)).toBeVisible();
  }, 10_000);
});
