import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { conversationRuns, moduleConversations } from "../board/moduleConversations";
import { readBoardRows } from "../board/boardQueries";
import { readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { createPhoneSession, type PhoneSession } from "../phoneSession";
import { FakeMac, SAMPLE_MAC } from "../testing/fakePhoneLink";
import { rawId, sampleId } from "../testing/sampleProject";
import { sampleConversationRow, sampleConversationRun, sampleRun } from "../testing/sampleRun";

let mac: FakeMac;
let session: PhoneSession;
let stop: () => void;
const project = sampleId("project", 1);
const module = { id: sampleId("module", 1), name: "Phone", folderLinked: true };
const settle = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const reads = () => mac.count("PhoneConversations");
const titles = () => moduleConversations(
  readBoardRows(project)?.conversations.conversations ?? [],
  conversationRuns(readAgentStatusHolding().runs),
  new Map([[module.id, module]]),
).map(({ title }) => title);

const lifecycle = (cursor: number, run: ReturnType<typeof sampleRun>, kind = "agent_run.lifecycle") =>
  mac.stream.event(cursor, kind, {
    agentRunId: run.agent_run_id, state: run.state, occurredAt: run.updated_at, run,
  });
const at = (minute: number) => ({ updated_at: `2026-08-22T10:${minute}:00Z` });

beforeEach(async () => {
  vi.useFakeTimers();
  vi.spyOn(Math, "random").mockReturnValue(0);
  mac = new FakeMac();
  mac.conversations = [sampleConversationRow("talk")];
  session = createPhoneSession(mac.link, SAMPLE_MAC);
  stop = session.start();
  await settle();
  mac.stream.snapshot(sampleConversationRun("talk"));
  mac.stream.caughtUp();
  await settle();
});

afterEach(() => {
  stop();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("the list of conversations", () => {
  it("comes with the board, for the whole project in one call", () => {
    expect(titles()).toEqual(["Title of talk"]);
    expect(mac.calls.filter(({ name }) => name === "PhoneConversations").map(({ variables }) => variables))
      .toEqual([{ projectId: rawId("project", 1) }]);
  });

  it("is read again once when a conversation appears that has no row", async () => {
    mac.conversations = [sampleConversationRow("fresh"), ...mac.conversations];
    lifecycle(2, sampleConversationRun("fresh", { state: "starting", ...at(20) }));
    await settle();
    expect(titles()).toContain("Untitled conversation");
    lifecycle(3, sampleConversationRun("fresh", at(21)));
    await settle(1_000);
    expect(reads()).toBe(2);
    expect(titles()).toEqual(["Title of talk", "Title of fresh"]);
    // It is on the list now, so its next step asks for nothing.
    lifecycle(4, sampleConversationRun("fresh", { state: "needs_input", ...at(22) }));
    await settle(1_000);
    expect(reads()).toBe(2);
  });

  it("is read again when one ends", async () => {
    lifecycle(2, sampleConversationRun("talk", { state: "exited", ...at(20) }), "agent_run.terminal");
    await settle(1_000);
    expect(reads()).toBe(2);
  });

  it.each(["renamed", "closed", "outside_activity"])("is read again when one is announced as %s", async (type) => {
    mac.conversations = [sampleConversationRow("talk", { title: "Named on the Mac" })];
    mac.stream.event(2, "agent_run.terminal_activity", {
      type, at: "2026-08-22T10:20:00Z", run: sampleConversationRun("talk"),
    });
    await settle(1_000);
    expect(reads()).toBe(2);
    expect(titles()).toEqual(["Named on the Mac"]);
  });

  it("is left alone by terminals and by tickets' chats", async () => {
    lifecycle(2, sampleConversationRun("terminal", { host: "terminal", ...at(20) }));
    lifecycle(3, sampleRun("ticket", 1, at(21)));
    mac.stream.event(4, "agent_run.terminal_activity", {
      type: "outside_activity", at: "2026-08-22T10:22:00Z", run: sampleRun("ticket", 1),
    });
    await settle(1_000);
    expect(reads()).toBe(1);
  });

  it("is read again after the connection was lost", async () => {
    mac.stream.end();
    await settle(2_000);
    mac.conversations = [sampleConversationRow("talk", { title: "Renamed meanwhile" })];
    mac.stream.snapshot(sampleConversationRun("talk"));
    mac.stream.caughtUp(9);
    await settle(1_000);
    expect(titles()).toEqual(["Renamed meanwhile"]);
  });
});
