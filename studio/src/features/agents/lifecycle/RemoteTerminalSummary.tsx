import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { CHAT_RUN_HOST, isLiveAgentRunState, selectRunState, useAgentStatusSelection } from "../status";
import { LifecycleBadge } from "../terminal";

/** Remote terminals have no local surface or provider controls. */
export function RemoteTerminalSummary({ taskId }: { taskId: string }) {
  const task = compactWorktrackerId(taskId);
  const terminals = useAgentStatusSelection((holding) =>
    Object.values(holding.runs).flatMap((run) => {
      const location = run.board_location;
      if (!location?.remote || run.host === CHAT_RUN_HOST || run.task_id === null ||
          compactWorktrackerId(run.task_id) !== task) return [];
      const state = selectRunState(holding, run.agent_run_id);
      if (!state || !isLiveAgentRunState(state)) return [];
      return [{ runId: run.agent_run_id, mac: location.mac_name, lastKnown: location.last_known, state }];
    }),
    (left, right) => left.length === right.length && left.every((run, index) => {
      const other = right[index];
      return run.runId === other?.runId && run.mac === other.mac &&
        run.state === other.state && run.lastKnown === other.lastKnown;
    }),
  );
  if (terminals.length === 0) return null;

  return (
    <span className="ml-2 inline-flex gap-2 text-xs text-text-muted">
      {terminals.map(({ runId, mac, lastKnown, state }) => (
        <span key={runId} className="inline-flex items-center gap-1">
          {mac}
          {state === "unknown" ? "Unknown" : <LifecycleBadge state={state} />}
          {lastKnown ? "Last known" : null}
        </span>
      ))}
    </span>
  );
}
