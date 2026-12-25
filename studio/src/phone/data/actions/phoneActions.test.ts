import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { PhoneLinkError } from "../../link/phoneLink";
import { readBoardRows } from "../board/boardQueries";
import type { MoveOption, PhoneActions } from "../phoneData";
import { usePhoneSession } from "../phoneSession";
import { connectedPhone, type ConnectedPhone } from "../testing/connectedPhone";
import { MacRefusal, type FakeMac } from "../testing/fakePhoneLink";
import {
  IMPLEMENT, rawId, READY, sampleId, sampleTicket, sampleWorkItem,
} from "../testing/sampleProject";
import { onAnotherMac, sampleRun } from "../testing/sampleRun";
import { OUTCOME_UNKNOWN } from "./refusalMessages";

let phone: ConnectedPhone;
let mac: FakeMac;
let actions: PhoneActions;

const ticketId = sampleId("ticket", 1);
const unreachable = new PhoneLinkError("unreachable", "");
const refused = (reason: string) => new PhoneLinkError("refused", "Raw text.", reason);
const start = () => actions.start({ requestId: "r1", ticketId, agent: "codex" });

beforeEach(async () => {
  phone = await connectedPhone(
    sampleRun("chat", 1),
    sampleRun("terminal", 2, { host: "terminal" }),
    sampleRun("away", 3, { board_location: onAnotherMac("Old Mac") }),
  );
  ({ mac, actions } = phone);
});

afterEach(() => phone.stop());

const lastCall = () => mac.calls.at(-1);

describe("starting", () => {
  it("asks the Mac with the caller's own request id", async () => {
    expect(await start()).toEqual({ ok: true, value: undefined });
    expect(mac.posts).toEqual([{
      path: "/runs/start",
      body: { requestId: "r1", issueId: ticketId, provider: "codex" },
    }]);
  });

  it.each([
    ["provider_not_activated", "This agent is turned off. Turn it on in Ticketry on the Mac, or pick the other one."],
    ["chat_host_unavailable", "Chat is not running on your Mac. Open Ticketry there and turn it on."],
    ["some_new_code", "Ticketry on your Mac refused this. Check it there."],
    ["outcome_pending", OUTCOME_UNKNOWN],
  ])("turns %s into a sentence", async (code, message) => {
    mac.onPost = () => { throw refused(code); };
    expect(await start()).toEqual({ ok: false, message });
  });

  it("sends what was picked for this one start", async () => {
    const pick = {
      model: { provider: "claude", model: "claude-opus-5-6", reasoning: "high" },
      justChat: true,
      note: "Look at the tests first.",
    } as const;
    await actions.start({ requestId: "r1", ticketId, agent: "claude", pick });
    await actions.start({
      requestId: "r2", ticketId, agent: "codex", pick: { model: null, justChat: false, note: null },
    });
    expect(mac.posts.map(({ body }) => body)).toEqual([
      // The model says whose it is; naming the agent too would drop it.
      { requestId: "r1", issueId: ticketId, choice: pick.model, note: pick.note, justChat: true },
      { requestId: "r2", issueId: ticketId, provider: "codex" },
    ]);
  });

  it("leaves the agent to the ticket's state when none is named", async () => {
    await actions.start({ requestId: "r1", ticketId, agent: null });
    expect(mac.posts[0]?.body).toEqual({ requestId: "r1", issueId: ticketId });
  });

  it("says that a failed launch needs another request, and that a lost answer does not", async () => {
    mac.onPost = () => { throw refused("chat_launch_rejected"); };
    expect(await start()).toEqual({
      ok: false, message: "The agent did not start on your Mac. Try again.", spent: true,
    });
    mac.onPost = () => { throw refused("outcome_pending"); };
    expect(await start()).not.toHaveProperty("spent");
  });

  it("does not guess when the Mac did not answer", async () => {
    mac.onPost = () => { throw unreachable; };
    expect(await start()).toEqual({
      ok: false,
      message: "Your Mac did not answer. It may have worked, so check before trying again.",
    });
  });

  it.each([
    [{ state: "offline", since: "" }, "Your Mac is offline. Try again when it is back."],
    [{ state: "connecting" }, "Still connecting to your Mac. Try again in a moment."],
    [{ state: "removed" }, "Your Mac no longer accepts this phone. Connect it again."],
  ] as const)("sends nothing while $0.state", async (connection, message) => {
    usePhoneSession.setState({ connection });
    expect(await start()).toEqual({ ok: false, message });
    expect(mac.posts).toEqual([]);
  });
});

describe("starting where an agent failed", () => {
  const state = (id: string) => readAgentStatusHolding().runs[id]?.state;

  beforeEach(async () => {
    phone.stop();
    phone = await connectedPhone(
      sampleRun("broken", 1, { state: "error" }),
      sampleRun("broken-terminal", 1, { state: "error", host: "terminal" }),
      sampleRun("broken-away", 1, { state: "error", board_location: onAnotherMac("Old Mac") }),
      sampleRun("broken-elsewhere", 2, { state: "error" }),
    );
    ({ mac, actions } = phone);
    mac.answers.EndChatConversation = () => ({
      update_agent_run: {
        __typename: "AgentRuns", id: "broken", status: "terminated", endedAt: "2026-08-22T11:00:00Z",
      },
    });
  });

  it("ends that ticket's failed chat on this Mac, and no other", async () => {
    expect((await start()).ok).toBe(true);
    expect(mac.calls.filter((call) => call.name === "EndChatConversation").map((call) => call.variables))
      .toEqual([{ id: "broken" }]);
    expect([state("broken"), state("broken-away"), state("broken-elsewhere")])
      .toEqual(["exited", "error", "error"]);
  });

  it("ends it before the start, so that the new one takes its place in the workflow", async () => {
    let before: string | undefined;
    mac.onPost = () => { before = state("broken"); return { agentRunId: "new" }; };
    await start();
    expect(before).toBe("exited");
  });

  it("still starts when it will not end", async () => {
    mac.answers.EndChatConversation = () => { throw new MacRefusal("chat_host_unavailable"); };
    expect((await start()).ok).toBe(true);
    expect(state("broken")).toBe("error");
  });
});

describe("building an idea now", () => {
  const build = () => actions.buildNow({ requestId: "r2", ticketId });
  const answer = (change: object) => ({
    run_now: {
      __typename: "RunNow", target_id: ticketId, code: "", detail: "", remedy: null,
      committed_state: { __typename: "S", id: rawId("state", IMPLEMENT), name: "Implement" },
      committed_issue_type: { __typename: "T", id: rawId("type", 1), name: "Story" },
      run: null, ...change,
    },
  });

  it("runs it in a chat, under the caller's request id", async () => {
    mac.answers.RunWorkTrackerWorkItemNow = () =>
      answer({ run: { __typename: "R", target_id: ticketId, agent: "codex", agent_run_id: "n" } });
    expect((await build()).ok).toBe(true);
    expect(lastCall()?.variables).toEqual({
      idOrKey: ticketId, requestIdentity: "r2", host: "t3_thread",
    });
  });

  it("says that it moved even though no agent started", async () => {
    mac.answers.RunWorkTrackerWorkItemNow = () => answer({ code: "module_folder_unusable" });
    expect(await build()).toEqual({
      ok: false,
      message: "It moved to Implement. Its module's folder is missing on your Mac. Check it in Ticketry there.",
      spent: true,
      moved: true,
    });
    mac.answers.RunWorkTrackerWorkItemNow = () =>
      answer({ code: "agent_not_configured", committed_state: null });
    expect(await build()).toEqual({
      ok: false,
      message: "No agent is set up for Implement. Set one up in Ticketry on the Mac.",
    });
    mac.answers.RunWorkTrackerWorkItemNow = () =>
      answer({ code: "story_has_subtasks", committed_state: null });
    expect(await build()).toEqual({
      ok: false,
      message: "This story has sub-tickets, maybe archived ones. Start those instead.",
    });
  });
});

describe("running sub-tickets one at a time", () => {
  const campaign = {
    __typename: "GraphRuns", root_id: ticketId, execution_mode: "serial",
    updated_at: "2026-08-22T10:00:00Z",
  };
  const graphRun = (launched: string[]) => () => ({
    graph_run_result: {
      __typename: "GraphRunResult", launched, dirty_base_task_ids: [],
      graph_run: campaign,
    },
  });
  const holding = (...nodes: object[]) => () =>
    ({ graph_run_holding: { __typename: "GraphRunsConnection", nodes } });

  it("creates the campaign, or continues the one that is there", async () => {
    mac.answers.ExecutionGraphRunHolding = holding();
    mac.answers.CreateExecutionGraphRun = graphRun(["child"]);
    mac.answers.UpdateExecutionGraphRun = graphRun(["child"]);
    expect((await actions.startGroup({ ticketId })).ok).toBe(true);
    expect(lastCall()).toMatchObject({
      name: "CreateExecutionGraphRun", variables: { executionMode: "serial" },
    });
    mac.answers.ExecutionGraphRunHolding = holding(campaign);
    await actions.startGroup({ ticketId });
    expect(lastCall()?.name).toBe("UpdateExecutionGraphRun");
  });

  it("says so when nothing started, and when it may not", async () => {
    mac.answers.ExecutionGraphRunHolding = holding();
    mac.answers.CreateExecutionGraphRun = graphRun([]);
    expect(await actions.startGroup({ ticketId })).toMatchObject({
      ok: false,
      message: "One of its sub-tickets may already be running, or they all wait for other tickets.",
    });
    mac.answers.CreateExecutionGraphRun = () => { throw new MacRefusal("subtree_run_not_enabled"); };
    expect(await actions.startGroup({ ticketId })).toMatchObject({
      message: "Sub-tickets cannot run from this state. Move the ticket, or start one of them.",
    });
  });
});

describe("stopping", () => {
  const state = (id: string) => readAgentStatusHolding().runs[id]?.state;

  it("ends a chat, and shows it ended at once", async () => {
    mac.answers.EndChatConversation = () => ({
      update_agent_run: {
        __typename: "AgentRuns", id: "chat", status: "terminated", endedAt: "2026-08-22T11:00:00Z",
      },
    });
    expect((await actions.stop({ runId: "chat" })).ok).toBe(true);
    expect(lastCall()).toMatchObject({ name: "EndChatConversation", variables: { id: "chat" } });
    expect(state("chat")).toBe("exited");
  });

  it("closes a terminal", async () => {
    mac.answers.UpdateTerminalSession = () => ({
      terminal_session: {
        __typename: "AgentTerminalSessions", agent_run_id: "terminal", module_id: "m", scope: "task",
        doc_rel_path: null, created_at: "2026-08-22T10:00:00Z", agent_run: null,
      },
    });
    expect((await actions.stop({ runId: "terminal" })).ok).toBe(true);
    expect(lastCall()?.variables).toMatchObject({ agentRunId: "terminal" });
    expect(state("terminal")).toBe("exited");
  });

  it("leaves another Mac's agent alone, and needs nothing for one that ended", async () => {
    const calls = mac.calls.length;
    expect(await actions.stop({ runId: "away" })).toEqual({
      ok: false, message: "This agent runs on Old Mac. Stop it there.",
    });
    expect((await actions.stop({ runId: "gone" })).ok).toBe(true);
    expect(mac.calls).toHaveLength(calls);
  });

  it("keeps an agent on the board when the Mac did not stop it", async () => {
    mac.answers.EndChatConversation = () => { throw new MacRefusal("chat_host_unavailable"); };
    expect(await actions.stop({ runId: "chat" })).toMatchObject({
      message: "Chat is not running on your Mac. Open Ticketry there and turn it on.",
    });
    expect(state("chat")).toBe("working");
  });
});

describe("moving", () => {
  const move = () => actions.move({ ticketId, stateId: sampleId("state", READY) });
  const option = (change: Partial<MoveOption>): MoveOption => ({
    state: { id: sampleId("state", READY), name: "Ready", group: "", color: "" },
    current: false, blocked: null, arrival: { agent: "claude", how: "new", otherMac: null }, ...change,
  });

  it("moves it on the board, and says whether an agent starts", async () => {
    phone.moves = [option({})];
    mac.answers.TransitionWorkTrackerWorkItem = () => ({
      update_work_item: { ...sampleWorkItem(sampleTicket(1, { state: READY })), state_revision: 2 },
    });
    expect(await move()).toEqual({ ok: true, value: { arrival: { agent: "claude", how: "new", otherMac: null } } });
    expect(readBoardRows(sampleId("project", 1))?.tickets.tickets.nodes[0]?.state_id)
      .toBe(rawId("state", READY));
  });

  it("does nothing when it is there already, and explains a refusal", async () => {
    phone.moves = [option({ current: true })];
    expect(await move()).toEqual({ ok: true, value: { arrival: null } });
    phone.moves = [];
    mac.answers.TransitionWorkTrackerWorkItem = () => { throw new MacRefusal("illegal_transition"); };
    expect(await move()).toEqual({ ok: false, message: "The workflow does not allow this move." });
  });
});

describe("talking to an agent", () => {
  const reply = () => actions.reply({ requestId: "r4", runId: "chat", text: "Go on" });
  const answer = () => actions.answer({
    requestId: "r5", runId: "chat", personRequestId: "q1", answer: { decision: "accept" },
  });

  it("sends the words, and reads the chat again", async () => {
    mac.onPost = () => ({ delivery: "sent" });
    expect(await reply()).toEqual({ ok: true, value: { confirmed: true } });
    expect(mac.posts).toEqual([
      { path: "/runs/chat/reply", body: { requestId: "r4", text: "Go on" } },
    ]);
    expect(phone.onSpoke).toHaveBeenCalledWith("chat");
  });

  it("does not call a message the Mac still has to deliver confirmed", async () => {
    mac.onPost = () => ({ delivery: "inFlight" });
    expect(await reply()).toEqual({ ok: true, value: { confirmed: false } });
  });

  it("does not call a rejected message sent", async () => {
    mac.onPost = () => ({ delivery: "rejected" });
    expect(await reply()).toEqual({
      ok: false, message: "The agent did not take this message.", spent: true,
    });
  });

  it("answers one request by its id, and shows what became of a closed one", async () => {
    expect((await answer()).ok).toBe(true);
    expect(mac.posts[0]).toEqual({
      path: "/runs/chat/answer",
      body: { requestId: "r5", personRequestId: "q1", answer: { decision: "accept" } },
    });
    phone.onSpoke.mockReset();
    mac.onPost = () => { throw refused("request_closed"); };
    expect(await answer()).toEqual({ ok: false, message: "This was already answered." });
    expect(phone.onSpoke).toHaveBeenCalledWith("chat");
  });
});
