import { beforeEach, describe, expect, it, vi } from "vitest";

import { readAgentStatusHolding, replaceAgentStatusHolding } from "../../features/agents/status/apolloHolding";
import { initializeStudioRuntime } from "../../runtime";
import { createPhoneRuntime } from "../../runtime/phoneRuntime";
import { resetStudioApolloClient } from "../../shared/apollo/client";
import { readBoardRows, writeBoardRows } from "./board/boardQueries";
import { forgetBoard, restoreBoard, saveBoard } from "./savedBoard";
import { FakeMac } from "./testing/fakePhoneLink";
import { sampleId, sampleLinks, sampleProjectOpen, sampleTicket } from "./testing/sampleProject";
import { heldRuns, sampleConversationRow, sampleRun } from "./testing/sampleRun";

const project = sampleId("project", 1);
const KEY = "ticketry.phone.board:v2:mac-1";

function putBoardOnScreen() {
  writeBoardRows(project, {
    project: sampleProjectOpen(),
    links: sampleLinks(),
    tickets: { tickets: { __typename: "Connection", nodes: [sampleTicket(1)] } } as never,
    conversations: { conversations: [sampleConversationRow("talk")] },
  });
  replaceAgentStatusHolding({
    projectId: project,
    complete: true,
    runs: heldRuns(sampleRun("run", 1, { state: "needs_input" }), sampleRun("ended", 1, { state: "exited" })),
    automationAttempts: {},
    automationByTask: {},
    stallEpoch: 0,
  });
}

beforeEach(() => initializeStudioRuntime(createPhoneRuntime(new FakeMac().link)));

describe("the saved board", () => {
  it("comes back whole in an app that starts without its Mac", async () => {
    vi.setSystemTime("2026-08-22T11:00:00Z");
    putBoardOnScreen();
    saveBoard("mac-1", project);
    vi.useRealTimers();
    await resetStudioApolloClient();
    expect(readBoardRows(project)).toBeNull();

    expect(restoreBoard("mac-1")).toEqual({ projectId: project, liveAt: "2026-08-22T11:00:00.000Z" });
    expect(readBoardRows(project)?.tickets.tickets.nodes[0]?.name).toBe("Ticket 1");
    expect(readBoardRows(project)?.conversations.conversations[0]?.title).toBe("Title of talk");
    expect(Object.keys(readAgentStatusHolding().runs)).toEqual(["run"]);
    // A snapshot has not confirmed it.
    expect(readAgentStatusHolding().complete).toBe(false);
  });

  it("belongs to one Mac, and is gone once forgotten", () => {
    putBoardOnScreen();
    saveBoard("mac-1", project);
    expect(restoreBoard("mac-2")).toBeNull();
    forgetBoard("mac-1");
    expect(restoreBoard("mac-1")).toBeNull();
  });

  it("drops what an earlier version of the app kept", () => {
    localStorage.setItem("ticketry.phone.board:v1:mac-1", "{}");
    expect(restoreBoard("mac-1")).toBeNull();
    expect(localStorage).toHaveLength(0);
  });

  it.each([
    ["cut short", "{\"projectId\":\"x"],
    ["from another version", JSON.stringify({ projectId: project, liveAt: "", runs: [], rows: { old: 1 } })],
    ["not a board", "7"],
  ])("ignores one that is %s", (_case, stored) => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    localStorage.setItem(KEY, stored);
    expect(restoreBoard("mac-1")).toBeNull();
    vi.restoreAllMocks();
  });

  it("keeps the one before when the phone's storage is full", () => {
    putBoardOnScreen();
    saveBoard("mac-1", project);
    const before = localStorage.getItem(KEY);
    // Replaced whole: assigning `setItem` on a real Storage only stores an item of that name.
    const full = vi.fn(() => { throw new DOMException("full", "QuotaExceededError"); });
    vi.stubGlobal("localStorage", { setItem: full });
    try {
      expect(() => saveBoard("mac-1", project)).not.toThrow();
    } finally {
      vi.unstubAllGlobals();
    }
    expect(full).toHaveBeenCalledOnce();
    expect(localStorage.getItem(KEY)).toBe(before);
  });

  it("saves nothing before there is a board", () => {
    saveBoard("mac-1", project);
    expect(localStorage.getItem(KEY)).toBeNull();
  });
});
