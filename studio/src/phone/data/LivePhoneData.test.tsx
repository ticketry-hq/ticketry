import { act, render, screen, waitFor } from "@testing-library/react";
import { StrictMode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PhoneLinkError } from "../link/phoneLink";
import type { RunConversation } from "../link/runConversation";
import { moduleCounts, nowItems, waitingCount } from "../parts/boardSelectors";
import { LivePhoneData } from "./LivePhoneData";
import { usePhoneData, type PhoneData } from "./phoneData";
import { FakeMac, SAMPLE_MAC } from "./testing/fakePhoneLink";
import { rawId, READY, sampleId, sampleTicket, sampleWorkItem } from "./testing/sampleProject";
import { sampleConversationElsewhere, sampleRun } from "./testing/sampleRun";

const ticketId = sampleId("ticket", 1);
let mac: FakeMac;
let data: PhoneData;
const onRemoved = vi.fn();

/** One open screen: a ticket's description and an agent's chat. */
function Screen({ runId }: { runId: string | null }) {
  data = usePhoneData();
  const detail = data.useTicketDetail(ticketId);
  const chat = data.useConversation(runId);
  return (
    <>
      <p data-testid="detail">
        {detail.status === "ready" ? detail.value.description : detail.status}
      </p>
      <p data-testid="chat">{chat.status === "ready" ? chat.value.sequence : chat.status}</p>
    </>
  );
}

function open(runId: string | null = null) {
  return render(
    <StrictMode>
      <LivePhoneData link={mac.link} mac={SAMPLE_MAC} onRemoved={onRemoved}>
        <Screen runId={runId} />
      </LivePhoneData>
    </StrictMode>,
  );
}

async function goLive(...runs: Parameters<FakeMac["stream"]["snapshot"]>) {
  await waitFor(() => expect(mac.streams.length).toBeGreaterThan(0));
  await act(async () => {
    mac.stream.snapshot(...runs);
    mac.stream.caughtUp();
  });
  await waitFor(() => expect(data.connection.state).toBe("live"));
}

const board = () => data.board.status === "ready" ? data.board.board : null;
const text = (id: string) => screen.getByTestId(id).textContent;

beforeEach(() => {
  mac = new FakeMac();
  mac.descriptions.set(rawId("ticket", 1), "As it was");
  onRemoved.mockReset();
});

describe("a paired phone", () => {
  it("shows the board with its runs, and follows both", async () => {
    open();
    expect(data.board.status).toBe("loading");
    await goLive(sampleRun("run", 1));
    expect(data.macName).toBe("Sample Mac");
    expect(board()?.projectName).toBe("Sample");
    expect(board()?.runByTicket.get(ticketId)?.label).toBe("working");
    expect(data.startOptions(ticketId).blocked).toBe("An agent is already on this ticket.");

    await act(async () => mac.stream.event(2, "agent_run.lifecycle", {
      agentRunId: "run", state: "exited", occurredAt: "2026-08-22T10:09:00Z",
    }));
    expect(board()?.runByTicket.size).toBe(0);
    expect(data.startOptions(ticketId).blocked).toBeNull();
    expect(data.moveOptions(ticketId)[0]).toMatchObject({ current: true });
  });

  it("follows a conversation on another Mac until it ends there", async () => {
    open();
    await goLive(sampleConversationElsewhere("talk", "Old Mac"));
    const tell = async (cursor: number, kind: string, run: ReturnType<typeof sampleRun>) =>
      act(async () => mac.stream.event(cursor, kind, {
        agentRunId: run.agent_run_id, state: run.state, occurredAt: run.updated_at, run,
      }));
    const now = () => nowItems(board()!, null).map(({ run }) => [run.label, run.otherMac]);
    expect(now()).toEqual([["working", "Old Mac"]]);

    await tell(2, "agent_run.lifecycle", sampleConversationElsewhere("talk", "Old Mac", {
      state: "needs_input", updated_at: "2026-08-22T10:20:00Z",
    }));
    expect(now()).toEqual([["question", "Old Mac"]]);
    expect(waitingCount(board()!)).toBe(1);
    expect(moduleCounts(board()!).get(sampleId("module", 1))).toMatchObject({ active: 1, waiting: 1 });

    await tell(3, "agent_run.terminal", sampleConversationElsewhere("talk", "Old Mac", {
      state: "exited", updated_at: "2026-08-22T10:30:00Z",
    }));
    expect(now()).toEqual([]);
    expect(board()?.conversations).toEqual([]);
    // This Mac has no name for it, so there was nothing to read again.
    expect(mac.count("PhoneConversations")).toBe(1);
  });

  it("moves a ticket on the board as soon as the Mac says so", async () => {
    open();
    await goLive();
    mac.answers.TransitionWorkTrackerWorkItem = () => ({
      update_work_item: { ...sampleWorkItem(sampleTicket(1, { state: READY })), state_revision: 2 },
    });
    await act(async () => {
      expect(await data.actions.move({ ticketId, stateId: sampleId("state", READY) }))
        .toEqual({ ok: true, value: { arrival: null } });
    });
    expect(board()?.tickets[0]?.stateId).toBe(sampleId("state", READY));
  });

  it("reads a description when it opens, and again when the ticket changes", async () => {
    open();
    expect(text("detail")).toBe("loading");
    await goLive();
    await waitFor(() => expect(text("detail")).toBe("As it was"));
    mac.descriptions.set(rawId("ticket", 1), "As it is");
    await act(async () => mac.stream.event(2, "work_item.changed", {
      workItemId: rawId("ticket", 1), moduleId: rawId("module", 1),
    }));
    await waitFor(() => expect(text("detail")).toBe("As it is"));
  });

  it("follows the open chat, and reads on as soon as the agent does something", async () => {
    const chat = (sequence: number): RunConversation =>
      ({ sequence, working: true, entries: [], truncated: false, request: null });
    mac.onGet = () => chat(3);
    open("run");
    await goLive(sampleRun("run", 1));
    await waitFor(() => expect(text("chat")).toBe("3"));
    expect(mac.gets[0]).toBe("/runs/run/conversation");
    mac.onGet = () => chat(4);
    await act(async () => mac.stream.event(2, "agent_run.lifecycle", {
      agentRunId: "run", state: "turn_complete", occurredAt: "2026-08-22T10:09:00Z",
    }));
    // Well before the next poll is due.
    await waitFor(() => expect(text("chat")).toBe("4"), { timeout: 500 });
    expect(mac.gets.at(-1)).toBe("/runs/run/conversation?after=3");
  });

  it("says why a chat cannot be read", async () => {
    mac.onGet = () => { throw new PhoneLinkError("refused", "", "run_not_found"); };
    open("run");
    await goLive(sampleRun("run", 1));
    await waitFor(() => expect(text("chat")).toBe("failed"));
  });
});

describe("a phone without its Mac", () => {
  it("opens to the board it saw last, and says how old it is", async () => {
    const first = open();
    await goLive(sampleRun("run", 1, { state: "needs_input" }));
    // The phone puts the app away.
    const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const before = Date.now();
    document.dispatchEvent(new Event("visibilitychange"));
    hidden.mockRestore();
    first.unmount();

    mac = new FakeMac();
    mac.failure = new PhoneLinkError("unreachable", "");
    open();
    expect(board()?.tickets[0]?.key).toBe("SMP-1");
    expect(board()?.runByTicket.get(ticketId)?.label).toBe("question");
    expect(await data.actions.start({ requestId: "r", ticketId, agent: "claude" }))
      .toEqual({ ok: false, message: "Still connecting to your Mac. Try again in a moment." });
    await waitFor(() => expect(data.connection.state).toBe("offline"), { timeout: 4_000 });
    const { connection } = data;
    expect(connection.state === "offline" && Date.parse(connection.since)).toBeGreaterThanOrEqual(before);
    expect(connection.state === "offline" && Date.parse(connection.since)).toBeLessThan(before + 1_000);
  });

  it("says what is wrong when there is nothing to show", async () => {
    mac.failure = new PhoneLinkError("unreachable", "");
    open();
    await waitFor(() => expect(data.board).toEqual({
      status: "failed",
      message: "Your Mac is not answering. Check that it is awake and Ticketry is open.",
    }), { timeout: 4_000 });
  });

  it("explains an empty Ticketry, and finds the project once there is one", async () => {
    const { project } = mac.project;
    mac.project = { ...mac.project, project: { ...project, nodes: [] } };
    open();
    await waitFor(() => expect(data.board).toEqual({
      status: "failed",
      message: "Ticketry on your Mac has no project yet. Create one there first.",
    }));
    mac.project = { ...mac.project, project };
    act(() => data.retry());
    await goLive();
    expect(board()?.projectName).toBe("Sample");
  });

  it("goes back to pairing once the Mac removed it", async () => {
    open();
    await goLive();
    mac.failure = new PhoneLinkError("removed", "");
    act(() => mac.stream.end());
    await waitFor(() => expect(onRemoved).toHaveBeenCalledTimes(1), { timeout: 3_000 });
    expect(mac.forgotten).toBe(1);
  });

  it("forgets the Mac, its board included", async () => {
    const { unmount } = open();
    await goLive();
    await act(() => data.disconnect());
    expect(mac.forgotten).toBe(1);
    // The person asked, so nobody has to be told.
    expect(onRemoved).not.toHaveBeenCalled();
    unmount();
    mac.failure = new PhoneLinkError("unreachable", "");
    open();
    expect(data.board.status).toBe("loading");
  });
});
