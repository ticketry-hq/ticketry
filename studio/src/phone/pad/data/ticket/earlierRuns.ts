import { modelDisplayName } from "../../../../features/agent-start/modelNames";
import { CHAT_RUN_HOST } from "../../../../features/agents/status/holdingRunHost";
import {
  TaskResumableTerminalSessionsDocument,
} from "../../../../features/agents/terminal/generated/terminalSessions.documents";
import {
  WorkItemEndedRunsDocument,
  type WorkItemEndedRunsQuery,
} from "../../../../features/agents/terminal/generated/workItemRunRestoration.documents";
import {
  compactWorktrackerId,
  publicWorktrackerTimestamp,
} from "../../../../shared/api/generatedWorktracker";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import { onlyRun, type Loaded } from "../../../data/phoneData";
import { useTicketRuns } from "../../../data/useTicketRuns";
import type { EarlierRun } from "./ticketData";
import { mapLoaded, useMacRead } from "./useMacRead";

const MOST_RUNS = 50;

type Row = WorkItemEndedRunsQuery["work_item"]["nodes"][number]["ended_runs"]["nodes"][number];

const sameRun = (left: string, right: string) =>
  compactWorktrackerId(left) === compactWorktrackerId(right);

function earlierRun(row: Row, endedAt: string, ticketId: string, resumable: ReadonlySet<string>): EarlierRun {
  const at = publicWorktrackerTimestamp(endedAt);
  return {
    run: onlyRun({
      id: row.agent_run_id,
      ticketId,
      agent: row.agent ?? "",
      label: "result",
      since: at,
      otherMac: null,
      chat: row.host === CHAT_RUN_HOST,
    }),
    model: row.launch_model ? modelDisplayName(row.launch_model) : null,
    endedAt: at,
    how: row.status === "lost" || row.status === "failed" ? row.status : "ended",
    resumable: resumable.has(compactWorktrackerId(row.agent_run_id)),
  };
}

/** A ticket's runs that are over, and which of them the Mac can take up again. */
export function useTicketEarlierRuns(
  ticketChanges: ChangeSignal,
  ticketId: string,
): Loaded<readonly EarlierRun[]> {
  const live = useTicketRuns(ticketId);
  const about = { ticketId, ticketChanges, refreshKey: live.map(({ id }) => id).join() };
  const ended = useMacRead({
    ...about,
    document: WorkItemEndedRunsDocument,
    variables: {
      issueId: compactWorktrackerId(ticketId), issueType: "task", scopes: ["task"], limit: MOST_RUNS,
    },
  });
  // Without it the list is still worth reading; only Resume is missing.
  const sessions = useMacRead({
    ...about,
    document: TaskResumableTerminalSessionsDocument,
    variables: { taskId: ticketId },
  });
  const resumable = new Set(sessions.status === "ready"
    ? sessions.value.resumable_sessions.map((session) => compactWorktrackerId(session.agent_run_id))
    : []);
  return mapLoaded(ended, ({ work_item }) => (work_item.nodes[0]?.ended_runs.nodes ?? [])
    .filter((row) => row.ended_at && !live.some(({ id }) => sameRun(id, row.agent_run_id)))
    .map((row) => earlierRun(row, row.ended_at!, ticketId, resumable))
    .sort((left, right) => Date.parse(right.endedAt) - Date.parse(left.endedAt)));
}
