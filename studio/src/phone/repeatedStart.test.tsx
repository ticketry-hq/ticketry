/** A conversation whose start was not answered, asked for again after the app was closed. */
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { OUTCOME_UNKNOWN } from "./data/actions/refusalMessages";
import { FakeMac } from "./data/testing/fakePhoneLink";
import { sampleConversationRow } from "./data/testing/sampleRun";
import { button, tap } from "./demo/renderDemoPhone";
import { PhoneLinkError } from "./link/phoneLink";
import { PhoneApp } from "./PhoneApp";

const WORDS = "Why is the sky blue?";
const AT = "2026-08-22T11:00:00+00:00";

let mac: FakeMac;
/** The runs the Mac made, by request id. A repeat only ever reads one. */
let runs: Map<string, Record<string, unknown>>;

const sheet = () => within(screen.getByRole("dialog", { name: "New conversation" }));
const message = () => screen.getByRole("textbox", { name: "First message" });
const conversations = () => screen.queryByRole("region", { name: "Conversations" });

async function openApp() {
  mac.streams.length = 0;
  render(<PhoneApp link={mac.link} />);
  await waitFor(() => expect(mac.streams.at(-1)?.closed).toBe(false));
  // What has ended is in the Mac's list, never in its live snapshot.
  await act(async () => {
    mac.stream.snapshot();
    mac.stream.caughtUp();
  });
  await waitFor(() => expect(button("Add or search")).toBeEnabled());
}

async function openNewConversation() {
  tap(button("Add or search"));
  tap(await screen.findByRole("button", { name: "New conversation" }));
}

/** The Mac took the start, but its answer never came, and the app was closed. */
async function startAndLoseTheAnswer(then: { run: object; row: object }) {
  mac.answers.CreateAgentRun = ({ input }) => {
    const { clientRequestId } = input as { clientRequestId: string };
    const first = runs.get(clientRequestId);
    if (first) return { agent_run_create: first };
    const id = `run-${runs.size + 1}`;
    runs.set(clientRequestId, {
      __typename: "AgentRuns", id, agent: "claude", host: "t3_thread",
      status: "running", endedAt: null, closedAt: null,
      ...(runs.size === 0 && then.run),
    });
    if (runs.size > 1) return { agent_run_create: runs.get(clientRequestId) };
    mac.conversations = [sampleConversationRow(id, { title: "Sky colour", ...then.row })];
    throw new PhoneLinkError("unreachable", "");
  };
  await openApp();
  await openNewConversation();
  fireEvent.change(message(), { target: { value: WORDS } });
  tap(sheet().getByRole("button", { name: "Phone" }));
  tap(button("Start"));
  await sheet().findByText(OUTCOME_UNKNOWN);
  cleanup();
  await openApp();
  await openNewConversation();
  expect(message()).toHaveValue(WORDS);
  tap(button("Start"));
}

beforeEach(() => {
  localStorage.clear();
  window.history.replaceState(null, "");
  mac = new FakeMac();
  mac.onGet = () => ({ sequence: 1, working: false, entries: [], truncated: false, request: null });
  runs = new Map();
});

describe("a start asked for again after a restart", () => {
  it("keeps the first message when the agent never started, and then really starts one", async () => {
    await startAndLoseTheAnswer({
      run: { status: "failed", endedAt: AT },
      row: { ended_at: AT, end_kind: "failed" },
    });
    await sheet().findByText("The agent did not start on your Mac. Try again.");
    expect(message()).toHaveValue(WORDS);
    expect(runs.size).toBe(1);

    tap(button("Try again"));
    await screen.findByLabelText("Message Claude");
    expect(runs.size).toBe(2);
  });

  it("says that the conversation was closed, and starts another only when asked", async () => {
    await startAndLoseTheAnswer({
      run: { status: "terminated", endedAt: AT, closedAt: AT },
      row: { ended_at: AT, end_kind: "terminated", closed_at: AT },
    });
    await sheet().findByText("This conversation was started, then closed. Try again to start a new one.");
    expect(message()).toHaveValue(WORDS);
    expect(runs.size).toBe(1);
    expect(screen.queryByText("Sky colour")).toBeNull();
    expect(conversations()).toBeNull();

    tap(button("Try again"));
    await screen.findByLabelText("Message Claude");
    expect(runs.size).toBe(2);
  });

  it("opens the chat that ran and ended meanwhile", async () => {
    await startAndLoseTheAnswer({
      run: { status: "terminated", endedAt: AT },
      row: { ended_at: AT, end_kind: "terminated" },
    });
    await waitFor(() => expect(screen.getByRole("banner")).toHaveTextContent(/Sky colour.*Ended/));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByLabelText("Message Claude")).toBeNull();
    expect(screen.queryByText(/Starting/)).toBeNull();
    tap(button("Back"));
    await waitFor(() => expect(conversations()).toHaveTextContent("Ended"));
    expect(runs.size).toBe(1);
  });
});
