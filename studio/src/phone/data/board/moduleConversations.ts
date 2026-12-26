import { CHAT_RUN_HOST, isChatHostedRun } from "../../../features/agents/status/holdingRunHost";
import { isConversationElsewhere } from "../../../features/agents/status/runScopes";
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
/** What the Mac calls one that nobody named. A person may give the same words as a name. */
const UNTITLED_ON_THE_MAC = "Untitled instant chat";

/** On this Mac: an Instant chat without a ticket. Terminals, shells and planning runs are none. */
export const isConversationHere = (run: RunRecord) =>
  !run.task_id && isChatHostedRun(run) && !run.board_location?.remote && run.scope === "instant";

/** Every conversation the live stream holds, ended and closed ones too until its next snapshot. */
export function conversationRuns(
  runs: Readonly<Record<string, RunRecord>>,
): readonly ConversationRun[] {
  return Object.values(runs).flatMap((run) => {
    const ended = run.state === "exited" ? "ended" : run.state === "lost" ? "lost" : null;
    // How one on another Mac ended is that Mac's to say.
    const elsewhere = isConversationElsewhere(run) && isChatHostedRun(run) && !ended;
    if (!isConversationHere(run) && !elsewhere) return [];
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

function titleOf(row: ConversationRow | undefined): string {
  if (row?.user_title?.trim()) return row.user_title;
  return row?.title.trim() && row.title !== UNTITLED_ON_THE_MAC ? row.title : UNTITLED;
}

const newestFirst = (left: string, right: string) => Date.parse(right) - Date.parse(left);

/** How many ended chats the Mac lists per module: `ENDED_CHAT_TICKET_LIMIT` in `instant_run_ticket/query.rs`. */
const ENDED_LISTED_PER_MODULE = 20;

interface EndOfChat {
  readonly id: string;
  readonly at: string;
}

/** The Mac's own order: by the end, then by id. Its times are finer than `Date` tells apart. */
function endedLater(one: EndOfChat, other: EndOfChat): boolean {
  const apart = Date.parse(one.at) - Date.parse(other.at);
  if (apart) return apart > 0;
  return one.at === other.at ? one.id > other.id : one.at > other.at;
}

/**
 * Whether a held chat that is on no list has made way there for newer ones.
 * While its module's list has room, or older ones than it, the list was only
 * not read again since it ended.
 */
function displacedFrom(rows: readonly ConversationRow[]): (run: ConversationRun) => boolean {
  const byModule = new Map<string, EndOfChat[]>();
  for (const row of rows) {
    if (row.host !== CHAT_RUN_HOST || !row.ended_at || row.closed_at) continue;
    const moduleId = publicWorktrackerId(row.module_id);
    const listed = byModule.get(moduleId) ?? [];
    byModule.set(moduleId, listed);
    listed.push({ id: row.agent_run_id, at: publicWorktrackerTimestamp(row.ended_at) });
  }
  return ({ id, moduleId, ended, run }) => {
    const listed = byModule.get(moduleId) ?? [];
    return ended !== null && listed.length >= ENDED_LISTED_PER_MODULE
      && listed.every((row) => endedLater(row, { id, at: run.since }));
  };
}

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
  const displaced = displacedFrom(rows);
  const all = [
    ...runs.filter((one) => rowById.has(one.id) || !displaced(one)).map((one) => {
      // The list also knows a failed end, which the stream only calls a failure.
      const row = rowById.get(one.id);
      const ended = (row && endOf(row)) ?? one.ended;
      // Closed on the Mac before the run held here has heard that it ended.
      const closed = one.closed || Boolean(!one.ended && row?.ended_at && row.closed_at);
      const since = row?.ended_at ? publicWorktrackerTimestamp(row.ended_at) : one.run.since;
      return { ...one, closed, ended, run: ended ? { ...one.run, since } : one.run };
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
