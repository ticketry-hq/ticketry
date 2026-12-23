import { TEMP_TASK_ID } from "../../../../../features/agents/types";
import { runWorkItem, startNormalRun } from "../../../../../features/work-items";
import type { WorkItem } from "../../../../../shared/api/types";
import { useGlobalShortcutLabel } from "../../../../navigation/useGlobalShortcutLabel";
import { dispatchAgentRunAction } from "../../../../../features/agents/actions/agentRunActions";
import { LifecycleBadge } from "../../../../../features/agents/terminal";
import { AGENT_RUN_ACTIONS } from "../../../../../app/navigation/actionIds";
import type { ActiveSubtreeRun } from "../../../../../features/execution";
import { SubtreeRunButton } from "./internal/SubtreeRunButton";
import { useSubtreeRunEligibility, useSubtreeRunLaunch } from "./internal/subtreeRun";
import {
  PARALLEL_SUBTREE_RUN_OFFERED,
  useSubtreeNormalRunCommand,
} from "./internal/subtreeRunShortcut";

export function SubtreeRunAction({
  task,
  moduleId,
  activeRun,
  runStateLoading,
  refreshRunState,
}: {
  task: WorkItem;
  moduleId: string | null;
  activeRun: ActiveSubtreeRun | null;
  runStateLoading: boolean;
  refreshRunState: () => Promise<void>;
}) {
  const isBranch = task.sub_issues_count > 0;
  const subtreeEligible = useSubtreeRunEligibility(task, moduleId);
  const shortcut = useGlobalShortcutLabel("normal-run-command");
  const branch = useSubtreeRunLaunch({
    item: task,
    actionName: "Run subtree",
    successMessage: "Subtree run started.",
    inertMessage:
      "Subtree run started nothing: every remaining work item is finished, blocked, or already running.",
    failureMessage: "Subtree execution could not be started",
    refreshRunState,
    execute: async () => {
      const result = await runWorkItem(
        task,
        moduleId ? { projectId: task.project_id, moduleId } : undefined,
      );
      return result.kind === "subtree"
        ? { launched: result.launched, dirty_base_task_ids: result.dirty_base_task_ids }
        : { launched: [] };
    },
  });

  const ownsShortcut = useSubtreeNormalRunCommand({
    mode: "parallel",
    taskId: task.id,
    armed: isBranch && subtreeEligible && !activeRun && !runStateLoading,
    launch: branch.launch,
  });

  if (task.id === TEMP_TASK_ID) return null;
  if (runStateLoading) return null;
  if (activeRun) {
    return (
      <span className="inline-flex items-center gap-1.5">
        <LifecycleBadge state={activeRun.state} />
        <button
          type="button"
          aria-label="Open subtree run"
          title="Open subtree run"
          onClick={() => void dispatchAgentRunAction(
            AGENT_RUN_ACTIONS.focusAgentRun,
            { runId: activeRun.runId },
          )}
          className="h-7 border border-pane-border px-2.5 text-sm text-text-muted hover:border-focus-accent hover:text-text-primary"
        >
          Open
        </button>
      </span>
    );
  }
  if (isBranch && PARALLEL_SUBTREE_RUN_OFFERED) {
    const unavailableReason = subtreeEligible
      ? undefined
      : "Subtree execution is not available in this item's current state.";
    return (
      <SubtreeRunButton
        name="Run subtree"
        pending={branch.pending}
        pendingLabel="Running…"
        onClick={() => startNormalRun(task.id)}
        disabled={!subtreeEligible}
        unavailableReason={unavailableReason}
        shortcut={subtreeEligible && ownsShortcut ? shortcut : null}
      />
    );
  }
  return null;
}
