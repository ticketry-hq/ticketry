import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { PhoneLinkError } from "../../link/phoneLink";
import { readBoardRows } from "../board/boardQueries";
import { createPhoneSession, usePhoneSession, type PhoneSession } from "../phoneSession";
import { FakeMac, SAMPLE_MAC } from "../testing/fakePhoneLink";
import { rawId, READY, sampleId, sampleTicket } from "../testing/sampleProject";
import { sampleRun } from "../testing/sampleRun";

let mac: FakeMac;
let session: PhoneSession;
let stop: () => void;

const connection = () => usePhoneSession.getState().connection.state;
const project = sampleId("project", 1);
const ticketNames = () => readBoardRows(project)?.tickets.tickets.nodes.map(({ name }) => name);
const runState = (id: string) => readAgentStatusHolding().runs[id]?.state;
const settle = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

beforeEach(async () => {
  vi.useFakeTimers();
  // No jitter: the backoff is then exactly its base.
  vi.spyOn(Math, "random").mockReturnValue(0);
  mac = new FakeMac();
  session = createPhoneSession(mac.link, SAMPLE_MAC);
  stop = session.start();
  await settle();
});

afterEach(() => {
  stop();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

async function goLive() {
  mac.stream.snapshot(sampleRun("run", 1));
  mac.stream.caughtUp();
  await settle();
}

describe("connecting", () => {
  it("reads the board only once the stream has caught up, and is live once it has it", async () => {
    mac.stream.snapshot(sampleRun("run", 1));
    await settle();
    expect(mac.count("PhoneTickets")).toBe(0);
    expect(connection()).toBe("connecting");

    mac.stream.caughtUp();
    await settle();
    expect(connection()).toBe("live");
    expect(ticketNames()).toEqual(["Ticket 1"]);
    expect(runState("run")).toBe("working");
  });

  it("connects again when the Mac accepts and then says nothing", async () => {
    await settle(15_000 + 1_000);
    expect(mac.streams).toHaveLength(2);
  });

  it("tries again, more and more slowly, when the board cannot be read", async () => {
    mac.answers.PhoneTickets = () => { throw new Error("broken"); };
    mac.stream.snapshot();
    mac.stream.caughtUp();
    await settle(1_000);
    expect(mac.streams).toHaveLength(2);
    expect(usePhoneSession.getState().loadFailure)
      .toBe("Ticketry on your Mac could not read the board.");
    mac.stream.snapshot();
    mac.stream.caughtUp();
    await settle(1_000);
    expect(mac.streams).toHaveLength(2);
    await settle(1_000);
    expect(mac.streams).toHaveLength(3);
  });
});

describe("facts", () => {
  beforeEach(goLive);

  const lifecycle = (id: string, state: string, occurredAt: string) =>
    ["agent_run.lifecycle", { agentRunId: id, state, occurredAt }] as const;

  it("shows a run's new state without reading anything again", async () => {
    const calls = mac.calls.length;
    mac.stream.event(2, ...lifecycle("run", "needs_input", "2026-08-22T10:07:00Z"));
    await settle(1_000);
    expect(runState("run")).toBe("needs_input");
    expect(mac.calls).toHaveLength(calls);
  });

  it("asks for a snapshot once when facts name runs it has never seen", async () => {
    mac.stream.event(2, ...lifecycle("new", "working", "2026-08-22T10:07:00Z"));
    mac.stream.event(3, ...lifecycle("new", "needs_input", "2026-08-22T10:07:01Z"));
    await settle(250);
    expect(mac.streams).toHaveLength(2);
    // It resumes where it was, and nobody is told: nothing was lost.
    expect(mac.stream.afterCursor).toBe(3);
    expect(connection()).toBe("live");
    mac.stream.snapshot(sampleRun("run", 1), sampleRun("new", 2, { state: "needs_input" }));
    expect(runState("new")).toBe("needs_input");
  });

  it("reads the tickets once for a burst of changes", async () => {
    const before = mac.count("PhoneTickets");
    const catalogs = mac.count("WorkTrackerProjectOpen");
    mac.tickets = [sampleTicket(1), sampleTicket(2, { state: READY })];
    const changed = vi.fn();
    session.ticketChanges.on(sampleId("ticket", 1), changed);
    for (const cursor of [2, 3, 4]) {
      mac.stream.event(cursor, "work_item.changed", {
        workItemId: rawId("ticket", 1), moduleId: rawId("module", 1),
      });
    }
    await settle(300);
    expect(mac.count("PhoneTickets")).toBe(before + 1);
    expect(mac.count("WorkTrackerProjectOpen")).toBe(catalogs);
    expect(ticketNames()).toEqual(["Ticket 1", "Ticket 2"]);
    expect(changed).toHaveBeenCalledTimes(3);
  });

  it("reads the workflow again when a state changes", async () => {
    const before = mac.count("WorkTrackerProjectOpen");
    mac.stream.event(2, "workflow_state.deleted", { stateId: rawId("state", 2) });
    await settle(300);
    expect(mac.count("WorkTrackerProjectOpen")).toBe(before + 1);
  });

  it("reads everything again after a reset, and only then applies newer facts", async () => {
    mac.stream.end();
    await settle(1_000);
    const before = mac.count("PhoneTickets");
    mac.stream.snapshot(sampleRun("run", 1));
    mac.stream.resetRequired(50);
    mac.stream.caughtUp(50);
    mac.stream.event(51, ...lifecycle("run", "turn_complete", "2026-08-22T10:08:00Z"));
    expect(runState("run")).toBe("working");
    await settle();
    expect(mac.count("PhoneTickets")).toBe(before + 1);
    expect(runState("run")).toBe("turn_complete");
    mac.stream.end();
    await settle(1_000);
    expect(mac.stream.afterCursor).toBe(51);
  });
});

describe("losing the Mac", () => {
  beforeEach(goLive);

  it("says nothing about a drop that heals within the grace", async () => {
    mac.stream.end();
    await settle(1_000);
    expect(connection()).toBe("live");
    mac.stream.snapshot(sampleRun("run", 1));
    mac.stream.caughtUp();
    await settle(10_000);
    expect(connection()).toBe("live");
  });

  it("says offline after the grace, keeps the board, and comes back by itself", async () => {
    vi.setSystemTime(new Date("2026-08-22T11:00:00Z"));
    mac.failure = new PhoneLinkError("unreachable", "");
    mac.stream.end();
    await settle(2_999);
    expect(connection()).toBe("live");
    await settle(1);
    expect(usePhoneSession.getState().connection)
      .toEqual({ state: "offline", since: "2026-08-22T11:00:00.000Z" });
    expect(ticketNames()).toEqual(["Ticket 1"]);

    mac.failure = null;
    await settle(15_000);
    await goLive();
    expect(connection()).toBe("live");
  });

  it("connects at once when the phone wakes or finds a network", async () => {
    mac.failure = new PhoneLinkError("unreachable", "");
    mac.stream.end();
    await settle(60_000);
    mac.failure = null;
    const before = mac.streams.length;
    window.dispatchEvent(new Event("online"));
    await settle();
    expect(mac.streams).toHaveLength(before + 1);
    document.dispatchEvent(new Event("visibilitychange"));
    await settle();
    expect(mac.streams).toHaveLength(before + 2);
  });

  it("stops for good once the Mac removed this phone", async () => {
    mac.failure = new PhoneLinkError("removed", "");
    mac.stream.end();
    await settle(1_000);
    expect(connection()).toBe("removed");
    mac.failure = null;
    const before = mac.streams.length;
    window.dispatchEvent(new Event("online"));
    await settle(60_000);
    expect(mac.streams).toHaveLength(before);
  });

  it("says when the two sides need an update, and looks again now and then", async () => {
    // As the app's Rust rejects: a plain object, not an Error.
    mac.failure = { code: "needs_update", message: "", reason: null };
    mac.stream.end();
    await settle(1_000);
    expect(connection()).toBe("needs_update");
    mac.failure = null;
    await settle(15_000);
    await goLive();
    expect(connection()).toBe("live");
  });
});
