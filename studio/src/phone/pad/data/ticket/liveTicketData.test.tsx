import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { readProjectOpen } from "../../../../features/projects/queries/readTransport";
import { OUTCOME_UNKNOWN } from "../../../data/actions/refusalMessages";
import { readBoardRows } from "../../../data/board/boardQueries";
import { PhoneDataProvider, type PhoneData } from "../../../data/phoneData";
import { usePhoneSession } from "../../../data/phoneSession";
import { usePhoneBoard } from "../../../data/board/usePhoneBoard";
import { connectedPhone, type ConnectedPhone } from "../../../data/testing/connectedPhone";
import { MacRefusal, type FakeMac } from "../../../data/testing/fakePhoneLink";
import {
  CANCELLED, DONE, IMPLEMENT, PHONE, rawId, REVIEW, sampleId, sampleTicket, sampleWorkItem, STORY,
} from "../../../data/testing/sampleProject";
import { sampleRun } from "../../../data/testing/sampleRun";
import { PhoneLinkError } from "../../../link/phoneLink";
import { liveTicketData } from "./liveTicketData";
import type { TicketData } from "./ticketData";

const ticketId = sampleId("ticket", 1);
const raw = (number: number) => rawId("ticket", number);
const lost = () => new PhoneLinkError("unreachable", "");

let phone: ConnectedPhone;
let mac: FakeMac;
let data: TicketData;

beforeEach(async () => {
  phone = await connectedPhone(sampleRun("live", 1));
  ({ mac } = phone);
  data = liveTicketData({ link: mac.link, session: phone.session });
});
afterEach(() => phone.stop());

const asked = (name: string) => mac.calls.filter((call) => call.name === name).map((call) => call.variables);
const setTickets = async (...tickets: FakeMac["tickets"]) => {
  mac.tickets = tickets;
  await act(() => phone.session.reloadTickets());
};
const listed = () => readBoardRows(sampleId("project", 1))!.tickets.tickets.nodes.map(({ id }) => id);

/** The hooks read the board from the phone's own data. */
function Board({ children }: { children: ReactNode }) {
  const board = usePhoneBoard(usePhoneSession().projectId)?.board;
  if (!board) return null;
  return (
    <PhoneDataProvider value={{ board: { status: "ready", board } } as unknown as PhoneData}>
      {children}
    </PhoneDataProvider>
  );
}
const watch = <T,>(read: () => T) => renderHook(read, { wrapper: Board }).result;

describe("saving a description", () => {
  const draft = { text: "Mine", startedFrom: "Before", version: null };
  const save = () => data.describe({ ticketId, draft });
  beforeEach(() => {
    mac.descriptions.set(raw(1), "Before");
    mac.answers.UpdateWorkTrackerWorkItemDetails = ({ description }) => {
      mac.descriptions.set(raw(1), description as string);
      return { update_work_item: sampleWorkItem(mac.tickets[0]!, description as string) };
    };
  });

  it("saves when the Mac still has what the edit started from", async () => {
    expect(await save()).toEqual({ ok: true });
    expect(asked("UpdateWorkTrackerWorkItemDetails")).toEqual([{ id: raw(1), description: "Mine" }]);
  });

  it("does not replace a text that changed meanwhile, and says what it is now", async () => {
    mac.descriptions.set(raw(1), "Someone else's");
    expect(await save()).toEqual({ ok: false, changed: { text: "Someone else's", version: null } });
    expect(asked("UpdateWorkTrackerWorkItemDetails")).toEqual([]);
  });

  it("counts a save whose answer was lost as saved on the next try", async () => {
    const answer = mac.answers.UpdateWorkTrackerWorkItemDetails!;
    mac.answers.UpdateWorkTrackerWorkItemDetails = (variables) => { answer(variables); throw lost(); };
    expect(await save()).toEqual({ ok: false, message: OUTCOME_UNKNOWN });
    expect(await save()).toEqual({ ok: true });
    expect(asked("UpdateWorkTrackerWorkItemDetails")).toHaveLength(1);
  });
});

describe("blockers", () => {
  beforeEach(async () => {
    await setTickets(sampleTicket(1, { blockedBy: [2] }), sampleTicket(2), sampleTicket(3));
    mac.answers.SetWorkTrackerBlockers = () => ({ update_work_item: sampleWorkItem(mac.tickets[0]!) });
  });

  it("changes one and leaves the others as the Mac has them now", async () => {
    // Added on the Mac a moment ago, which the board here does not show yet.
    mac.tickets = [sampleTicket(1, { blockedBy: [2, 4] }), ...mac.tickets.slice(1)];
    await data.addBlocker({ ticketId, blockerId: sampleId("ticket", 3) });
    await data.removeBlocker({ ticketId, blockerId: sampleId("ticket", 2) });
    expect(asked("SetWorkTrackerBlockers").map(({ blockedByIds }) => blockedByIds)).toEqual([
      [raw(2), raw(4), raw(3)],
      [raw(4)],
    ]);
  });

  it("says in plain words that two tickets cannot wait for each other", async () => {
    mac.answers.SetWorkTrackerBlockers = () => { throw new MacRefusal("blocker_cycle"); };
    expect(await data.addBlocker({ ticketId, blockerId: sampleId("ticket", 3) })).toEqual({
      ok: false, message: "That would make the two wait for each other, so neither could go on.",
    });
  });
});

describe("the ticket's place", () => {
  beforeEach(() => setTickets(sampleTicket(1), sampleTicket(2), sampleTicket(3)));

  it("goes between two neighbours, and the list is read again", async () => {
    mac.answers.ReorderWorkTrackerWorkItem = () => ({ reorder_work_item: sampleWorkItem(mac.tickets[0]!) });
    const reads = mac.count("PhoneTickets");
    const place = { beforeId: sampleId("ticket", 2), afterId: null };
    expect(await data.reorder({ ticketId, place })).toMatchObject({ ok: true });
    expect(asked("ReorderWorkTrackerWorkItem")).toEqual([{ id: raw(1), beforeId: raw(2), afterId: null }]);
    expect(mac.count("PhoneTickets")).toBe(reads + 1);
  });

  it("can be the top of a module", async () => {
    mac.answers.ReparentWorkTrackerWorkItem = () => ({ update_work_item: sampleWorkItem(mac.tickets[0]!) });
    await data.setParent({ ticketId, parentId: sampleId("module", PHONE) });
    expect(asked("ReparentWorkTrackerWorkItem")).toEqual([{ id: raw(1), parentId: rawId("module", PHONE) }]);
  });
});

describe("adding and deleting", () => {
  it("makes one sub-ticket when the answer to the first try was lost", async () => {
    const added = sampleTicket(7, { parent: 1, name: "Small part" });
    mac.answers.CreateWorkTrackerWorkItem = () => {
      mac.tickets = [...mac.tickets, added];
      throw lost();
    };
    const input = { parentId: ticketId, typeId: sampleId("type", STORY), name: "Small part" };
    expect(await data.addSubTicket(input)).toEqual({ ok: false, message: OUTCOME_UNKNOWN });
    expect(await data.addSubTicket(input)).toEqual({ ok: true, value: { ticketId: sampleId("ticket", 7) } });
    expect(asked("CreateWorkTrackerWorkItem")).toEqual([expect.objectContaining({ parentId: raw(1) })]);
  });

  it("takes a deleted ticket off the board, and says why one with sub-tickets stays", async () => {
    await setTickets(sampleTicket(1), sampleTicket(2));
    mac.answers.DeleteWorkTrackerWorkItem = () => { throw new MacRefusal("conflict"); };
    expect(await data.remove({ ticketId })).toMatchObject({ ok: false, message: /^It has sub-tickets/ });
    mac.answers.DeleteWorkTrackerWorkItem = () => {
      mac.tickets = mac.tickets.slice(1);
      return { delete_work_item: true };
    };
    expect(await data.remove({ ticketId })).toMatchObject({ ok: true });
    expect(listed()).toEqual([raw(2)]);
  });
});

describe("what the ticket's screen reads", () => {
  it("tells the history in sentences", async () => {
    mac.answers.WorkTrackerTicketHistory = () => ({
      history: {
        __typename: "Connection",
        nodes: [
          { id: "3", kind: "state_move", field: "state", winningValue: "Review", replacedValue: "Removed state", winningPersonLabel: "Sam", winningMacName: "Mini" },
          { id: "2", kind: "settlement", field: "state_id", winningValue: rawId("state", REVIEW), replacedValue: rawId("state", IMPLEMENT), winningPersonLabel: null, winningMacName: null },
          { id: "1", kind: "settlement", field: "name", winningValue: "New", replacedValue: "Old", winningPersonLabel: null, winningMacName: "Mini" },
        ].map((entry) => ({
          __typename: "History", occurredAt: "2026-08-22T10:00:00Z", winningMacId: null, replacedMacId: null,
          replacedMacName: null, replacedPersonLabel: null, ...entry,
        })),
        pageInfo: { __typename: "PageInfo", hasNextPage: false },
      },
    });
    const result = watch(() => data.useHistory(ticketId, 10));
    await waitFor(() => expect(result.current).toMatchObject({
      status: "ready",
      value: {
        lines: [
          { text: "Moved from a removed state to Review", by: "Sam on Mini" },
          { text: "State was changed on two Macs. Kept Review, not Implement", by: null },
          { text: "Title was changed on two Macs. Kept “New”, not “Old”", by: "Mini" },
        ],
        hasOlder: false,
      },
    }));
  });

  it("says that a read failed, and reads again when asked to", async () => {
    mac.answers.WorkTrackerTicketHistory = () => { throw new MacRefusal("anything"); };
    const result = watch(() => data.useHistory(ticketId, 10));
    await waitFor(() => expect(result.current).toEqual({
      status: "failed", message: "Your Mac could not read it.",
    }));
    mac.answers.WorkTrackerTicketHistory = () => ({
      history: { __typename: "Connection", nodes: [], pageInfo: { __typename: "PageInfo", hasNextPage: false } },
    });
    act(() => phone.session.retry());
    await waitFor(() => expect(result.current.status).toBe("ready"));
  });

  it("lists a Story's findings in Review alone, cancelled ones too, and cancels one", async () => {
    mac.project = {
      ...mac.project,
      issue_types: {
        ...mac.project.issue_types,
        nodes: mac.project.issue_types.nodes.map((type) =>
          type.name === "Bug" ? { ...type, name: "Implementation" } : type),
      },
    };
    const finding = (number: number, state: number, archived = false) =>
      sampleTicket(number, { parent: 1, type: 2, state, archived });
    const place = "Wrong.\n\nPath: src/a.ts\nLines: 3-9";
    const children = [finding(2, IMPLEMENT), finding(3, DONE), finding(4, CANCELLED, true)];
    mac.answers.WorkTrackerReviewFindings = () => ({
      findings: { __typename: "Connection", nodes: children.map((one, at) => sampleWorkItem(one, at ? "" : place)) },
    });
    mac.answers.TransitionWorkTrackerWorkItem = () => ({ update_work_item: sampleWorkItem(children[0]!) });
    await readProjectOpen(sampleId("project", 1), "network-only");
    await setTickets(sampleTicket(1, { state: REVIEW }), ...children.slice(0, 2));

    const result = watch(() => data.useFindings(ticketId));
    await waitFor(() => expect(result.current).toMatchObject({
      status: "ready",
      value: [
        { key: "SMP-2", location: { path: "src/a.ts", lineStart: 3, lineEnd: 9 }, queued: true, settled: false },
        { key: "SMP-3", location: null, settled: true },
        { key: "SMP-4", settled: true },
      ],
    }));
    await data.cancelFinding({ findingId: sampleId("ticket", 2) });
    expect(asked("TransitionWorkTrackerWorkItem")).toEqual([
      { id: raw(2), targetStateId: rawId("state", CANCELLED) },
    ]);

    await setTickets(sampleTicket(1, { state: IMPLEMENT }));
    await waitFor(() => expect(result.current).toBeNull());
  });
});

describe("earlier runs", () => {
  const run = (id: string, host: string, ended: string | null, status = "exited") => ({
    __typename: "AgentRuns", agent_run_id: id, agent: "claude", scope: "task", status, host,
    workflow_chat: false, closed_at: null, started_at: "2026-08-22T08:00:00Z", ended_at: ended, exit_code: 0,
    launch_state: null, launch_model: "claude-opus-5-6", stage_skill_availability: null,
    provider_session_id: null, terminal_session: { __typename: "Connection", nodes: [] },
  });
  const session = {
    __typename: "AgentRuns", agent: "claude", status: "exited", scope: "task", agent_run_id: "terminal",
    started_at: "2026-08-22T08:00:00Z", ended_at: "2026-08-22T09:00:00Z", launch_state: null,
    launch_model: "claude-opus-5-6", provider_session_id: "s", resumed_from: null,
  };
  beforeEach(() => {
    mac.answers.WorkItemEndedRuns = () => ({
      work_item: {
        __typename: "Connection",
        nodes: [{
          __typename: "WorktrackerIssue", id: raw(1), project_id: rawId("project", 1), module_id: rawId("module", 1),
          ended_runs: {
            __typename: "Connection",
            nodes: [
              run("terminal", "terminal", "2026-08-22T09:00:00Z"),
              run("chat", "t3_thread", "2026-08-22T10:00:00Z", "failed"),
              run("live", "t3_thread", "2026-08-22T10:00:00Z"),
            ],
          },
        }],
      },
    });
    mac.answers.TaskResumableTerminalSessions = () => ({ resumable_sessions: [session] });
  });

  it("are listed the newest first, and say which one the Mac can take up again", async () => {
    const result = watch(() => data.useEarlierRuns(ticketId));
    await waitFor(() => expect(result.current).toMatchObject({
      status: "ready",
      value: [
        { run: { id: "chat", chat: true }, how: "failed", model: "Opus 5.6", resumable: false },
        { run: { id: "terminal", chat: false }, how: "ended", resumable: true },
      ],
    }));
  });

  it("go on under the caller's own request id", async () => {
    const result = watch(() => data.useEarlierRuns(ticketId));
    await waitFor(() => expect(result.current).toMatchObject({ value: [{}, { resumable: true }] }));
    mac.answers.ResumeTerminalSession = () => ({
      terminal_session: {
        __typename: "TerminalSession", scope: "task", agent_run_id: "again", module_id: "m", doc_rel_path: null,
        created_at: "2026-08-22T11:00:00Z", agent_run: null,
      },
    });
    const input = { requestId: "r1", ticketId, runId: "terminal" };
    expect(await data.resume(input)).toEqual({ ok: true, value: { runId: "again" } });
    expect(asked("ResumeTerminalSession")).toEqual([expect.objectContaining({
      clientRequestId: "r1", resumeFromAgentRunId: "terminal", kind: "task", provider: "claude",
      workingDirectoryIdentity: `task:${raw(1)}`,
    })]);
    mac.answers.ResumeTerminalSession = () => { throw new MacRefusal("cwd_missing"); };
    expect(await data.resume(input)).toMatchObject({ ok: false, message: /^The folder it worked in is gone/ });
  });
});

describe("how an agent can start", () => {
  const choices = () => watch(() => data.useStartChoices(ticketId)).current;

  it("is open beside a live agent, with every model that is turned on", () => {
    expect(choices()).toEqual({
      blocked: null,
      stageBlocked: null,
      models: [{ provider: "codex", model: "sample-codex-model", name: "Sample Codex Model", efforts: [] }],
    });
  });

  it("is only a chat where the state tells an agent nothing", async () => {
    await setTickets(sampleTicket(1, { state: REVIEW }));
    expect(choices()).toMatchObject({ blocked: null, stageBlocked: expect.stringMatching(/^No agent is set up for Review/) });
    await setTickets(sampleTicket(1, { state: DONE }));
    expect(choices().blocked).toMatch(/^This ticket is Done/);
  });
});

it("changes nothing while the Mac is away", async () => {
  usePhoneSession.setState({ connection: { state: "offline", since: "" } });
  expect(await data.rename({ ticketId, name: "New" })).toEqual({
    ok: false, message: "Your Mac is offline. Try again when it is back.",
  });
  expect(asked("UpdateWorkTrackerWorkItemDetails")).toEqual([]);
});
