import { isChatHostedRun } from "../../../features/agents/status/holdingRunHost";
import { isAwaitingUser } from "../../../features/agents/status/runPresentation";
import { isAgentlessRun } from "../../../features/agents/status/runScopes";
import type { RunRecord } from "../../../features/agents/status/types";
import {
  publicWorktrackerId,
  publicWorktrackerTimestamp,
} from "../../../shared/api/generatedWorktracker";
import type { PhoneRun, RunLabel } from "../phoneData";

/** What a run needs from a person. An idle terminal still reads as working: it has not ended. */
export function runLabel(state: RunRecord["state"]): RunLabel {
  switch (state) {
    case "needs_input": return "question";
    case "permission_required": return "permission";
    case "error":
    case "lost": return "failed";
    case "turn_complete": return "result";
    case "starting": return "starting";
    default: return "working";
  }
}

const startedAt = (run: RunRecord) =>
  Date.parse(publicWorktrackerTimestamp(run.started_at ?? run.updated_at));

const isFailed = (run: RunRecord) => runLabel(run.state) === "failed";

/** Waiting for a person, then live, then failed; the newest of equals. */
function compareRuns(left: RunRecord, right: RunRecord): number {
  const rank = (run: RunRecord) => isAwaitingUser(run.state) ? 0 : isFailed(run) ? 2 : 1;
  return rank(left) - rank(right) || startedAt(right) - startedAt(left);
}

/** Another Mac's lost run is that Mac's to clear up; this one cannot tell how it ended. */
const isLostElsewhere = (run: RunRecord) =>
  run.state === "lost" && Boolean(run.board_location?.remote);

const isPresent = (run: RunRecord) =>
  run.state !== "exited" && !run.closed_at && !isLostElsewhere(run);

const newestOf = (runs: readonly RunRecord[]): RunRecord | undefined =>
  [...runs].sort((left, right) => startedAt(right) - startedAt(left))[0];

function chosenRun(runs: readonly RunRecord[]): RunRecord | null {
  const run = runs.filter(isPresent).sort(compareRuns)[0];
  if (!run) return null;
  // A later run that ended well, or was stopped, is the newer word on a failure.
  const superseded = isFailed(run)
    && runs.some((other) => startedAt(other) > startedAt(run));
  return superseded ? null : run;
}

export const otherMacOf = ({ board_location: location }: RunRecord) =>
  location?.remote ? location.mac_name || "another Mac" : null;

function phoneRun(run: RunRecord, ticketId: string, all: readonly RunRecord[]): PhoneRun {
  const present = all.filter(isPresent);
  const workflow = newestOf(present.filter((one) => one.workflow_chat && one.state !== "lost"));
  return {
    id: run.agent_run_id,
    ticketId,
    agent: run.agent ?? "",
    label: runLabel(run.state),
    since: publicWorktrackerTimestamp(run.updated_at),
    otherMac: otherMacOf(run),
    chat: isChatHostedRun(run),
    newestId: newestOf(present)?.agent_run_id ?? run.agent_run_id,
    workflowRun: workflow
      ? { id: workflow.agent_run_id, agent: workflow.agent ?? "", label: runLabel(workflow.state), otherMac: otherMacOf(workflow) }
      : null,
  };
}

function groupRuns(runs: Readonly<Record<string, RunRecord>>, include?: ReadonlySet<string>) {
  const byTicket = new Map<string, RunRecord[]>();
  for (const run of Object.values(runs)) {
    // A plain shell has no agent to steer.
    if (!run.task_id || isAgentlessRun(run)) continue;
    const ticketId = publicWorktrackerId(run.task_id);
    if (include && !include.has(ticketId)) continue;
    const list = byTicket.get(ticketId);
    if (list) list.push(run);
    else byTicket.set(ticketId, [run]);
  }
  return byTicket;
}

/** The one run each ticket shows, by ticket id. */
export function runsByTicket(
  runs: Readonly<Record<string, RunRecord>>,
): ReadonlyMap<string, PhoneRun> {
  const byTicket = groupRuns(runs);
  const chosen = new Map<string, PhoneRun>();
  for (const [ticketId, list] of byTicket) {
    const run = chosenRun(list);
    if (run) chosen.set(ticketId, phoneRun(run, ticketId, list));
  }
  return chosen;
}

/** All live runs, oldest first per ticket. A later run only supersedes failures on its own ticket. */
export function runsOfTicket(
  runs: Readonly<Record<string, RunRecord>>,
  tickets: string | readonly string[],
): readonly PhoneRun[] {
  const ids = new Set(typeof tickets === "string" ? [tickets] : tickets);
  const groups = groupRuns(runs, ids);
  return [...ids].flatMap((id) => {
    const all = groups.get(id) ?? [];
    return all
      .filter((run) => isPresent(run) && !(isFailed(run)
        && all.some((other) => startedAt(other) > startedAt(run))))
      .sort((left, right) => startedAt(left) - startedAt(right))
      .map((run) => phoneRun(run, id, all));
  });
}

/** Whether two choices draw the same board: a run's every output tick is not news. */
export function sameRuns(
  left: ReadonlyMap<string, PhoneRun>,
  right: ReadonlyMap<string, PhoneRun>,
): boolean {
  if (left.size !== right.size) return false;
  return [...left].every(
    ([ticketId, run]) => JSON.stringify(run) === JSON.stringify(right.get(ticketId)),
  );
}
