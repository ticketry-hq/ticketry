/** What a phone keeps of unsent words when it restarts, is removed, or pairs with another Mac. */
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { FakeMac, MacRefusal } from "./data/testing/fakePhoneLink";
import { button, tap } from "./demo/renderDemoPhone";
import { PhoneLinkError, type PairedMac, type PhoneLink } from "./link/phoneLink";
import { PhoneApp } from "./PhoneApp";

const WORDS = "Words for the first Mac";
const BEFORE_MACS_WERE_TOLD_APART = "ticketry-phone.unsent:v1";

const FIRST: PairedMac = { address: "http://127.0.0.1:45210", macId: "mac-a", macName: "First Mac" };
const SECOND: PairedMac = { address: "https://second.example", macId: "mac-b", macName: "Second Mac" };

/** Which Mac the phone holds a sign-in for. It outlives the app, as the phone's own storage does. */
let paired: PairedMac | null;
let next: PairedMac;
let macs: Record<string, FakeMac>;
/** Starts a Mac has taken and not answered yet. */
let unanswered: (() => void)[];
let holdStarts: boolean;

const mac = () => macs[paired!.macId]!;
const link: PhoneLink = {
  paired: async () => paired,
  pair: async () => (paired = next),
  forget: async () => { paired = null; },
  get: (path) => mac().link.get(path),
  post: (path, body) => mac().link.post(path, body),
  documentUrl: (documentId, path) => mac().link.documentUrl(documentId, path),
  graphQl: {
    graphql_execute: async (requestJson) => {
      const asked = mac();
      if (holdStarts && JSON.parse(requestJson).operationName === "CreateAgentRun") {
        await new Promise<void>((answer) => unanswered.push(answer));
      }
      return asked.link.graphQl.graphql_execute(requestJson);
    },
    graphql_subscribe: (...input) => mac().link.graphQl.graphql_subscribe(...input),
    graphql_unsubscribe: async () => true,
  },
};

const message = () => screen.getByRole("textbox", { name: "First message" });
/** Everything in this phone's storage. */
const stored = () => Array.from({ length: localStorage.length }, (_, index) =>
  localStorage.getItem(localStorage.key(index)!)).join("\n");
const starts = (of: FakeMac) => of.calls.filter(({ name }) => name === "CreateAgentRun")
  .map(({ variables }) => variables.input as { clientRequestId: string; prompt: string });

async function goLive() {
  const before = mac();
  await waitFor(() => expect(before.streams.at(-1)?.closed).toBe(false));
  await act(async () => {
    before.stream.snapshot();
    before.stream.caughtUp();
  });
  await waitFor(() => expect(button("Add or search")).toBeEnabled());
}

async function openApp() {
  render(<PhoneApp link={link} />);
  await goLive();
}

async function restart() {
  cleanup();
  mac().streams.length = 0;
  await openApp();
}

async function openNewConversation() {
  tap(button("Add or search"));
  tap(await screen.findByRole("button", { name: "New conversation" }));
  return message();
}

async function write(words: string) {
  fireEvent.change(await openNewConversation(), { target: { value: words } });
}

/** In the module with a folder. */
function start() {
  tap(within(screen.getByRole("dialog")).getByRole("button", { name: "Phone" }));
  tap(button("Start"));
}

/** The Mac stops accepting the phone, which finds out on its own. */
async function removePhone() {
  const { macName } = paired!;
  mac().failure = new PhoneLinkError("removed", "");
  act(() => mac().stream.end());
  await screen.findByText(new RegExp(`was removed from ${macName}`), undefined, { timeout: 3_000 });
}

async function pairWith(chosen: PairedMac) {
  next = chosen;
  macs[chosen.macId] = freshMac();
  fireEvent.change(screen.getByLabelText("Code"), { target: { value: "K7M2-P9QR" } });
  tap(button("Connect"));
  await waitFor(() => expect(paired).toEqual(chosen));
  await goLive();
}

function freshMac() {
  const created = new FakeMac();
  created.answers.CreateAgentRun = () => { throw new MacRefusal("chat_host_unavailable"); };
  return created;
}

beforeEach(() => {
  localStorage.clear();
  window.history.replaceState(null, "");
  paired = FIRST;
  macs = { [FIRST.macId]: freshMac() };
  unanswered = [];
  holdStarts = false;
});

describe("a first message kept for one Mac", () => {
  it("returns with its request after a restart, also when that Mac has a new address", async () => {
    await openApp();
    await write(WORDS);
    start();
    await screen.findByText(/Chat is not running on your Mac/);
    paired = { ...FIRST, address: "https://first.example" };
    await restart();
    expect(await openNewConversation()).toHaveValue(WORDS);
    start();
    await waitFor(() => expect(starts(mac())).toHaveLength(2));
    expect(starts(mac())[1]).toEqual(starts(mac())[0]);
  });

  it("is not offered to a second Mac after the first one removed the phone", async () => {
    await openApp();
    await write(WORDS);
    start();
    await screen.findByText(/Chat is not running on your Mac/);
    const [asked] = starts(mac());
    await removePhone();
    expect(stored()).not.toContain(WORDS);

    await pairWith(SECOND);
    expect(await openNewConversation()).toHaveValue("");
    fireEvent.change(message(), { target: { value: WORDS } });
    start();
    await waitFor(() => expect(starts(mac())).toHaveLength(1));
    expect(starts(mac())[0]!.clientRequestId).not.toBe(asked!.clientRequestId);
  });

  it("is not offered to a second Mac after the person left the first one", async () => {
    await openApp();
    await write(WORDS);
    mac().failure = new PhoneLinkError("needs_update", "");
    act(() => mac().stream.end());
    tap(await screen.findByRole("button", { name: "Connect another Mac" }, { timeout: 3_000 }));
    await screen.findByRole("heading", { name: "Connect your Mac" });
    expect(stored()).not.toContain(WORDS);
    await pairWith(SECOND);
    expect(await openNewConversation()).toHaveValue("");
  });

  it.each([
    ["another Mac", SECOND],
    ["the same Mac", FIRST],
  ])("does not come back with an answer that arrives after pairing with %s", async (_, chosen) => {
    await openApp();
    await write(WORDS);
    holdStarts = true;
    start();
    await waitFor(() => expect(unanswered).toHaveLength(1));
    const first = mac();
    await removePhone();
    await pairWith(chosen);
    await write("Words for this pairing");

    // Turned down for good, so the phone notes that the request is used up.
    first.failure = null;
    first.answers.CreateAgentRun = () => { throw new MacRefusal("chat_launch_rejected"); };
    await act(async () => {
      unanswered[0]!();
      await waitFor(() => expect(starts(first)).toHaveLength(1));
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
    expect(message()).toHaveValue("Words for this pairing");
    expect(stored()).not.toContain(WORDS);
    await restart();
    expect(await openNewConversation()).toHaveValue("Words for this pairing");
  });
});

describe("words kept before they were filed by Mac", () => {
  const keepOldWords = () => localStorage.setItem(BEFORE_MACS_WERE_TOLD_APART, JSON.stringify({
    conversation: { text: WORDS, moduleId: null, agent: null, request: null },
  }));

  it("stay with the Mac the phone is paired with", async () => {
    keepOldWords();
    await openApp();
    expect(await openNewConversation()).toHaveValue(WORDS);
    expect(localStorage.getItem(BEFORE_MACS_WERE_TOLD_APART)).toBeNull();
  });

  it("are dropped by a phone that has no Mac, which cannot tell whose they are", async () => {
    paired = null;
    keepOldWords();
    render(<PhoneApp link={link} />);
    await screen.findByRole("heading", { name: "Connect your Mac" });
    await pairWith(SECOND);
    expect(await openNewConversation()).toHaveValue("");
    expect(stored()).not.toContain(WORDS);
  });
});
