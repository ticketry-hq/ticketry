import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { conversationRuns, moduleConversations } from "../board/moduleConversations";
import { readBoardRows } from "../board/boardQueries";
import { readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { createPhoneSession, type PhoneSession } from "../phoneSession";
import { FakeMac, SAMPLE_MAC } from "../testing/fakePhoneLink";
import { PHONE, rawId, sampleId, SITE } from "../testing/sampleProject";
import { sampleConversationRow, sampleConversationRun, sampleRun } from "../testing/sampleRun";

let mac: FakeMac;
let session: PhoneSession;
let stop: () => void;
const project = sampleId("project", 1);
const modules = new Map([PHONE, SITE].map((number) => {
  const id = sampleId("module", number);
  return [id, { id, name: `Module ${number}`, folderLinked: true }];
}));
const settle = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const reads = () => mac.count("PhoneConversations");
const listed = () => moduleConversations(
  readBoardRows(project)?.conversations.conversations ?? [],
  conversationRuns(readAgentStatusHolding().runs),
  modules,
);
const titles = () => listed().map(({ title }) => title);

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

describe("a module where more chats end than the Mac lists", () => {
  const ENDED_LISTED = 20;
  const chats = Array.from({ length: ENDED_LISTED + 1 }, (_, index) => `chat-${String(index).padStart(2, "0")}`);
  const inSite = { module_id: sampleId("module", SITE) };
  const endsAt = (index: number) => `2026-08-22T10:${20 + index}:00Z`;
  /** What the Mac answers once the first `count` chats have ended: the live ones, then the last twenty that ended. */
  const macLists = (count: number) => {
    const ended = chats.slice(0, count)
      .map((id, index) => sampleConversationRow(id, { ended_at: endsAt(index), end_kind: "exited" }));
    mac.conversations = [
      ...chats.slice(count).map((id) => sampleConversationRow(id)),
      ...ended.reverse().slice(0, ENDED_LISTED),
      sampleConversationRow("site-over", {
        module_id: rawId("module", SITE), ended_at: "2026-08-22T09:00:00Z", end_kind: "exited",
      }),
      sampleConversationRow("site-live", { module_id: rawId("module", SITE) }),
    ];
  };
  /** As the Mac tells it: the end alone, without the run. */
  const end = (index: number) => {
    macLists(index + 1);
    mac.stream.event(index + 2, "agent_run.terminal", {
      agentRunId: chats[index], state: "exited", outcome: "exited", occurredAt: endsAt(index),
    });
  };
  const reconnect = async (...runs: ReturnType<typeof sampleRun>[]) => {
    mac.stream.end();
    await settle(2_000);
    mac.stream.snapshot(...runs);
    mac.stream.caughtUp();
    await settle(1_000);
  };
  const shown = () => listed().map(({ id, title, ended }) => [id, title, ended]);
  const site = () => listed().filter(({ moduleId }) => moduleId === inSite.module_id).map(({ id }) => id);

  beforeEach(async () => {
    macLists(0);
    await reconnect(...chats.map((id) => sampleConversationRun(id)), sampleConversationRun("site-live", inSite));
    expect(listed()).toHaveLength(chats.length + 2);
  });

  it("shows each end at once, and then the same twenty as after the next connection", async () => {
    for (const index of chats.keys()) {
      end(index);
      expect(listed().find(({ id }) => id === chats[index])).toMatchObject({ ended: "ended" });
      await settle(1_000);
    }
    const whileConnected = shown();
    expect(whileConnected.map(([, title]) => title)).not.toContain("Untitled conversation");
    expect(whileConnected.map(([id]) => id)).toEqual([
      "site-live", ...chats.slice(1).reverse(), "site-over",
    ]);
    expect(site()).toEqual(["site-live", "site-over"]);
    await reconnect(sampleConversationRun("site-live", inSite));
    expect(shown()).toEqual(whileConnected);
  });

  it("settles on the same twenty when all end before the list is read", async () => {
    for (const index of chats.keys()) end(index);
    expect(listed().filter(({ ended }) => ended)).toHaveLength(chats.length + 1);
    await settle(1_000);
    expect(listed().map(({ id }) => id)).toEqual(["site-live", ...chats.slice(1).reverse(), "site-over"]);
  });

  it("drops one that began and ended before any list had it, once twenty ended later", async () => {
    lifecycle(2, sampleConversationRun("brief", { state: "exited", started_at: "2026-08-22T10:09:00Z", ...at(10) }));
    expect(shown()).toContainEqual(["brief", "Untitled conversation", "ended"]);
    macLists(chats.length);
    await session.reloadConversations();
    expect(listed().map(({ id }) => id)).not.toContain("brief");
  });
});
