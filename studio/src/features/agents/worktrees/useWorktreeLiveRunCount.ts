import { useAgentStatusSelection, selectTaskRunCount } from "../status";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";

/** Status streams and restored rows may retain different UUID spellings. */
export function useWorktreeLiveRunCount(ownerId: string) {
  const owner = compactWorktrackerId(ownerId);
  return useAgentStatusSelection((holding) => {
    const taskIds = [...new Set(Object.values(holding.runs).flatMap((run) =>
      run.task_id && compactWorktrackerId(run.task_id) === owner ? [run.task_id] : [],
    ))];
    return selectTaskRunCount(holding, owner, taskIds);
  });
}
