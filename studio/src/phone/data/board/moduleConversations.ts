import { CHAT_RUN_HOST, isChatHostedRun } from "../../../features/agents/status/holdingRunHost";
import { isAgentlessRun } from "../../../features/agents/status/runScopes";
import type { RunRecord } from "../../../features/agents/status/types";
import { publicWorktrackerId, publicWorktrackerTimestamp } from "../../../shared/api/generatedWorktracker";
import type { PhoneConversationsQuery } from "../generated/phoneConversations.documents";
import { onlyRun, type PhoneConversation, type PhoneModule } from "../phoneData";
import { otherMacOf, runLabel } from "./runChoice";

type ConversationRow = PhoneConversationsQuery["conversations"][number];

/** One conversation as the live stream knows it: everything but its name. */
export interface ConversationRun extends Omit<PhoneConversation, "title"> {
  readonly startedAt: string;
  readonly closed: boolean;
}

export const UNTITLED = "Untitled conversation";
/** What the Mac calls one that nobody named. */
const UNTITLED_ON_THE_MAC = "Untitled instant chat";

/** On this Mac: an Instant chat without a ticket. Terminals, shells and planning runs are none. */
export const isConversationHere = (run: RunRecord) =>
  !run.task_id && isChatHostedRun(run) && !run.board_location?.remote && run.scope === "instant";

/** Another Mac reports every run as a task's, so one without a ticket is the sign there. */
const isConversationElsewhere = (run: RunRecord) =>
  !run.task_id && isChatHostedRun(run) && Boolean(run.board_location?.remote) && !isAgentlessRun(run);

/** Every conversation the live stream holds, ended and closed ones too until its next snapshot. */
export function conversationRuns(
  runs: Readonly<Record<string, RunRecord>>,
): readonly ConversationRun[] {
  return Object.values(runs).flatMap((run) => {
    const ended = run.state === "exited" ? "ended" : run.state === "lost" ? "lost" : null;
    // How one on another Mac ended is that Mac's to say.
    if (!isConversationHere(run) && !(isConversationElsewhere(run) && !ended)) return [];
    return {
      id: run.agent_run_id,
      moduleId: publicWorktrackerId(run.module_id),
      run: onlyRun({
        id: run.agent_run_id,
        ticketId: null,
        agent: run.agent ?? "",
        label: runLabel(run.state),
        since: publicWorktrackerTimestamp(run.updated_at),
        otherMac: otherMacOf(run),
        chat: true,
      }),
      ended,
      outsideActivity: Boolean(run.outside_activity_at),
      startedAt: publicWorktrackerTimestamp(run.started_at ?? run.updated_at),
      closed: Boolean(run.closed_at),
    };
  });
}

/** Whether both draw the same: a run's every output tick is not news. */
export const sameConversationRuns = (
  left: readonly ConversationRun[],
  right: readonly ConversationRun[],
) => JSON.stringify(left) === JSON.stringify(right);

function endOf(row: ConversationRow): ConversationRun["ended"] {
  if (!row.ended_at) return null;
  return row.end_kind === "lost" || row.end_kind === "failed" ? row.end_kind : "ended";
}

/** An ended chat the stream no longer holds. A live one always has a run there. */
const endedRow = (row: ConversationRow): ConversationRun => ({
  id: row.agent_run_id,
  moduleId: publicWorktrackerId(row.module_id),
  run: onlyRun({
    id: row.agent_run_id,
    ticketId: null,
    agent: row.agent ?? "",
    label: "result",
    since: publicWorktrackerTimestamp(row.ended_at ?? row.started_at),
    otherMac: null,
    chat: true,
  }),
  ended: endOf(row),
  outsideActivity: Boolean(row.outside_activity_at),
  startedAt: publicWorktrackerTimestamp(row.started_at),
  closed: Boolean(row.closed_at),
});

const titleOf = (row: ConversationRow | undefined) =>
  row?.title.trim() && row.title !== UNTITLED_ON_THE_MAC ? row.title : UNTITLED;

const newestFirst = (left: string, right: string) => Date.parse(right) - Date.parse(left);

/**
 * The conversations a person sees. Status comes from the stream; names, and
 * chats that ended before it was opened, come from the Mac's list.
 */
export function moduleConversations(
  rows: readonly ConversationRow[],
  runs: readonly ConversationRun[],
  moduleById: ReadonlyMap<string, PhoneModule>,
): readonly PhoneConversation[] {
  const rowById = new Map(rows.map((row) => [row.agent_run_id, row]));
  const held = new Set(runs.map(({ id }) => id));
  const all = [
    ...runs.map((one) => {
      // The list also knows a failed end, which the stream only calls a failure.
      const row = rowById.get(one.id);
      const ended = (row && endOf(row)) ?? one.ended;
      const since = row?.ended_at ? publicWorktrackerTimestamp(row.ended_at) : one.run.since;
      return { ...one, ended, run: ended ? { ...one.run, since } : one.run };
    }),
    ...rows.filter((row) => row.host === CHAT_RUN_HOST && row.ended_at && !held.has(row.agent_run_id))
      .map(endedRow),
  ];
  return all
    .filter(({ closed, moduleId }) => !closed && moduleById.has(moduleId))
    .sort((a, b) =>
      Number(a.ended !== null) - Number(b.ended !== null)
      || (a.ended ? newestFirst(a.run.since, b.run.since) : newestFirst(a.startedAt, b.startedAt)))
    .map(({ startedAt: _, closed: __, ...one }) => ({ ...one, title: titleOf(rowById.get(one.id)) }));
}
