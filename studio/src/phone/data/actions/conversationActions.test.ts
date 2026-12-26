import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { PhoneLinkError } from "../../link/phoneLink";
import { readBoardRows } from "../board/boardQueries";
import { conversationRuns, moduleConversations } from "../board/moduleConversations";
import type { PhoneActions } from "../phoneData";
import { usePhoneSession } from "../phoneSession";
import { connectedPhone, type ConnectedPhone } from "../testing/connectedPhone";
import { MacRefusal, type FakeMac } from "../testing/fakePhoneLink";
import { sampleId } from "../testing/sampleProject";
import { sampleConversationRow as row, sampleConversationRun } from "../testing/sampleRun";
import { OUTCOME_UNKNOWN } from "./refusalMessages";

let phone: ConnectedPhone;
let mac: FakeMac;
let actions: PhoneActions;
const moduleId = sampleId("module", 1);
const ask = { requestId: "r1", moduleId, agent: null, text: "Why is the sky blue?" } as const;
const run = { __typename: "AgentRuns", id: "talk", status: "terminated", endedAt: "2026-08-22T11:00:00Z" };

const board = () => moduleConversations(
  readBoardRows(sampleId("project", 1))?.conversations.conversations ?? [],
  conversationRuns(readAgentStatusHolding().runs),
  new Map([[moduleId, { id: moduleId, name: "Phone", folderLinked: true }]]),
);
const one = (id: string) => board().find((conversation) => conversation.id === id);
const calls = (name: string) => mac.calls.filter((call) => call.name === name).map((call) => call.variables);

beforeEach(async () => {
  phone = await connectedPhone(sampleConversationRun("talk", { outside_activity_at: "2026-08-22T10:30:00Z" }));
  ({ mac, actions } = phone);
  mac.answers.CreateAgentRun = () => ({
    agent_run_create: {
      __typename: "AgentRuns", id: "new", agent: "claude", host: "t3_thread", status: "running",
      endedAt: null, closedAt: null,
    },
  });
});

afterEach(() => phone.stop());

describe("starting a conversation", () => {
  it("sends the words with their request id, and has it on the board before the stream does", async () => {
    mac.conversations = [row("new", { title: "Sky colour" })];
    expect(await actions.startConversation(ask)).toEqual({ ok: true, value: { runId: "new" } });
    expect(calls("CreateAgentRun")).toEqual([{ input: {
      clientRequestId: "r1", projectId: sampleId("project", 1), moduleId, prompt: "Why is the sky blue?",
    } }]);
    expect(one("new")).toMatchObject({ ended: null, run: { agent: "claude", label: "starting", chat: true } });
    // Its name follows, from the list.
    await vi.waitFor(() => expect(one("new")?.title).toBe("Sky colour"));
  });

  it("names the agent the person picked", async () => {
    await actions.startConversation({ ...ask, agent: "codex" });
    expect(calls("CreateAgentRun")[0]).toMatchObject({ input: { provider: "codex" } });
  });

  it("gives way to the first thing the Mac says of it, whatever the phone's clock says", async () => {
    await actions.startConversation(ask);
    const run = sampleConversationRun("new", { state: "needs_input", updated_at: "2020-01-01T00:00:00Z" });
    mac.stream.event(2, "agent_run.lifecycle", {
      agentRunId: "new", state: "needs_input", occurredAt: run.updated_at, run,
    });
    await vi.waitFor(() => expect(one("new")?.run.label).toBe("question"));
  });

  it("waits for the first try when the same request is made again meanwhile", async () => {
    const both = await Promise.all([actions.startConversation(ask), actions.startConversation(ask)]);
    expect(both[1]).toEqual(both[0]);
    expect(calls("CreateAgentRun")).toHaveLength(1);
  });

  it.each([
    ["chat_host_unavailable", "Chat is not running on your Mac. Open Ticketry there and turn it on.", undefined],
    ["terminal_launch_busy", "This conversation is already starting. Wait a moment.", undefined],
    ["chat_launch_rejected", "The agent did not start on your Mac. Try again.", true],
    ["terminal_launch_conflict",
      "This was sent before. Look for its conversation, or change the message to start another.", undefined],
    ["some_new_code", "Ticketry on your Mac refused this. Check it there.", undefined],
  ])("turns %s into a sentence", async (code, message, spent) => {
    mac.answers.CreateAgentRun = () => { throw new MacRefusal(code); };
    const refusal = await actions.startConversation(ask);
    expect(refusal).toEqual({ ok: false, message, ...(spent && { spent }) });
    expect(one("new")).toBeUndefined();
  });

  describe("that the Mac had already taken", () => {
    const AT = "2026-08-22T11:00:00+00:00";
    const answersWith = (change: object) => {
      mac.answers.CreateAgentRun = () => ({
        agent_run_create: {
          __typename: "AgentRuns", id: "talk", agent: "claude", host: "t3_thread", status: "running",
          endedAt: null, closedAt: null, ...change,
        },
      });
      // Only what the phone writes itself can change the board.
      mac.answers.PhoneConversations = () => { throw new Error("The list does not answer."); };
    };
    const NOT_STARTED = { ok: false, message: "The agent did not start on your Mac. Try again.", spent: true };
    const CLOSED = {
      ok: false, message: "This conversation was started, then closed. Try again to start a new one.", spent: true,
    };

    it("opens one that still runs, and leaves what the board knows of it", async () => {
      answersWith({});
      expect(await actions.startConversation(ask)).toEqual({ ok: true, value: { runId: "talk" } });
      expect(one("talk")).toMatchObject({ ended: null, run: { label: "working" } });
    });

    it.each([
      ["terminated", "ended"],
      ["exited", "ended"],
      ["lost", "lost"],
    ])("opens one that ended as %s, as it ended", async (status, ended) => {
      answersWith({ id: "over", status, endedAt: AT });
      expect(await actions.startConversation(ask)).toEqual({ ok: true, value: { runId: "over" } });
      expect(one("over")).toMatchObject({ ended, run: { since: AT } });
    });

    it.each([
      ["never started", { status: "failed", endedAt: AT }, NOT_STARTED],
      ["never started and was put away", { status: "failed", endedAt: AT, closedAt: AT }, NOT_STARTED],
      ["was closed", { status: "terminated", endedAt: AT, closedAt: AT }, CLOSED],
    ])("puts none on the board that %s", async (_case, change, refusal) => {
      answersWith({ id: "gone", ...change });
      expect(await actions.startConversation(ask)).toEqual(refusal);
      expect(one("gone")).toBeUndefined();
    });

    it("takes a closed one off the board that the live stream still shows", async () => {
      answersWith({ status: "terminated", endedAt: AT, closedAt: AT });
      expect(one("talk")).toBeDefined();
      expect(await actions.startConversation(ask)).toEqual(CLOSED);
      expect(one("talk")).toBeUndefined();
    });

    it("does not bring back one that was closed while the answer was on its way", async () => {
      answersWith({});
      const run = sampleConversationRun("talk", { state: "exited", updated_at: AT });
      mac.stream.event(2, "agent_run.terminal", {
        agentRunId: "talk", state: "exited", outcome: "terminated", occurredAt: run.updated_at,
      });
      mac.stream.event(3, "agent_run.terminal_activity", {
        type: "closed", at: run.updated_at, run: { ...run, closed_at: run.updated_at },
      });
      await vi.waitFor(() => expect(one("talk")).toBeUndefined());
      await actions.startConversation(ask);
      expect(one("talk")).toBeUndefined();
    });
  });

  it("does not guess when the Mac did not answer, and keeps the request good", async () => {
    mac.failure = new PhoneLinkError("unreachable", "");
    expect(await actions.startConversation(ask)).toEqual({ ok: false, message: OUTCOME_UNKNOWN });
  });

  it("sends nothing while offline", async () => {
    usePhoneSession.setState({ connection: { state: "offline", since: "" } });
    expect((await actions.startConversation(ask)).ok).toBe(false);
    expect(calls("CreateAgentRun")).toEqual([]);
  });
});

describe("managing a conversation", () => {
  const listed = async (...rows: ReturnType<typeof row>[]) => {
    mac.conversations = rows;
    await phone.session.reloadConversations();
  };
  /** From here on only what the phone writes itself can change the board. */
  const freezeList = () => {
    mac.answers.PhoneConversations = () => { throw new Error("The list does not answer."); };
  };

  const takeNames = () => {
    mac.answers.UpdateInstantConversationTitle = ({ title }) => ({
      run: { __typename: "AgentRuns", id: "talk", conversationTitle: title },
    });
  };

  it.each([
    ["Sky"],
    // The Mac's own words for a chat without a name.
    ["Untitled instant chat"],
  ])("shows the new name %s at once, over the one Codex or the Mac gave", async (title) => {
    await listed(row("talk"));
    freezeList();
    takeNames();
    expect((await actions.renameConversation({ runId: "talk", title })).ok).toBe(true);
    expect(calls("UpdateInstantConversationTitle")).toEqual([{ agentRunId: "talk", title }]);
    expect(one("talk")?.title).toBe(title);
  });

  it("keeps the new name when a list that was read before it arrives after it", async () => {
    await listed(row("talk"));
    let arrive = (_: object) => {};
    mac.answers.PhoneConversations = () => new Promise((resolve) => { arrive = resolve; });
    const reading = phone.session.reloadConversations();
    await vi.waitFor(() => expect(calls("PhoneConversations").length).toBeGreaterThan(1));
    takeNames();
    await actions.renameConversation({ runId: "talk", title: "Sky" });
    freezeList();
    arrive({ conversations: [row("talk")] });
    await reading.catch(() => {});
    expect(one("talk")?.title).toBe("Sky");
  });

  it("says why a name was not taken", async () => {
    mac.answers.UpdateInstantConversationTitle = () => { throw new MacRefusal("conversation_title_ineligible"); };
    expect(await actions.renameConversation({ runId: "talk", title: "Sky" }))
      .toEqual({ ok: false, message: "This conversation has ended, so its name stays." });
  });

  it.each([
    ["a live one", {}],
    ["one that ended before the app opened", { agent_run_id: "over", ended_at: run.endedAt, end_kind: "exited" }],
  ])("takes %s off the board once closed", async (_case, change) => {
    await listed(row("talk", change));
    freezeList();
    const id = "agent_run_id" in change ? change.agent_run_id : "talk";
    mac.answers.CloseChatConversation = () => ({
      update_agent_run: { ...run, id, closedAt: "2026-08-22T11:00:00Z" },
    });
    expect(one(id)).toBeDefined();
    expect((await actions.closeConversation({ runId: id })).ok).toBe(true);
    expect(one(id)).toBeUndefined();
  });

  it("keeps one the Mac did not close", async () => {
    mac.answers.CloseChatConversation = () => { throw new MacRefusal("agent_run_close_failed"); };
    expect(await actions.closeConversation({ runId: "talk" }))
      .toEqual({ ok: false, message: "Your Mac could not save this. Try again." });
    expect(one("talk")).toBeDefined();
  });

  it("lists a stopped one as ended", async () => {
    mac.answers.EndChatConversation = () => ({ update_agent_run: run });
    expect((await actions.stop({ runId: "talk" })).ok).toBe(true);
    expect(one("talk")).toMatchObject({ ended: "ended", run: { since: run.endedAt } });
  });

  it("clears the mark of activity outside Ticketry, and keeps it when refused", async () => {
    mac.answers.AcknowledgeChatOutsideActivity = () => { throw new MacRefusal("agent_run_read_failed"); };
    expect((await actions.acknowledgeActivity({ runId: "talk" })).ok).toBe(false);
    expect(one("talk")?.outsideActivity).toBe(true);
    mac.answers.AcknowledgeChatOutsideActivity = () => ({ update_agent_run: run });
    expect((await actions.acknowledgeActivity({ runId: "talk" })).ok).toBe(true);
    expect(one("talk")?.outsideActivity).toBe(false);
  });
});
