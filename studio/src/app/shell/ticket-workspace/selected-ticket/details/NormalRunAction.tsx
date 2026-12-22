import { useCallback, useEffect, useId, useRef, useState } from "react";
import {
  launchDefaultAgent,
  type ChosenRunHost,
} from "../../../../../features/agents/terminal";
import { toastLaunchRefusal } from "../../../../../features/agents/launch-refusal";
import {
  RunHostChip,
  RunSplitButton,
  useRunHostOverride,
} from "../../../../../features/agents/run-host";
import { TEMP_TASK_ID } from "../../../../../features/agents/types";
import {
  refreshSubtreeRunCapabilities,
  useLaunchBindingStatesQuery,
} from "../../../../../features/settings";
import {
  registerNormalRunCommand,
  runWorkItem,
  startNormalRun,
} from "../../../../../features/work-items";
import {
  announceRunItemOutcome,
  watchNewTaskRunTab,
  type NewTaskRunTabWatch,
} from "../../../../../features/work-items";
import type { WorkItem } from "../../../../../shared/api/types";
import { IconPlay } from "../../../../../shared/ui/icons";
import { KeyBadge } from "../../../../../shared/ui/KeyChordHint";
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

export function NormalRunAction({
  task,
  moduleId,
}: {
  task: WorkItem;
  moduleId: string | null;
}) {
  const { data: launchBindingStates } = useLaunchBindingStatesQuery(
    task.project_id,
  );
  const eligible =
    task.id !== TEMP_TASK_ID &&
    moduleId !== null &&
    task.state !== null &&
    launchBindingStates?.[task.issue_type]?.includes(task.state) === true;

  if (!eligible) return null;

  return (
    <RunItemAction
      task={task}
      moduleId={moduleId}
      registerShortcut={task.sub_issues_count === 0}
    />
  );
}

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

export function RunItemAction({
  task,
  moduleId,
  registerShortcut = true,
}: {
  task: WorkItem;
  moduleId: string | null;
  registerShortcut?: boolean;
}) {
  const [pending, setPending] = useState(false);
  const shortcut = useGlobalShortcutLabel("normal-run-command");
  const override = useRunHostOverride();
  const chipId = useId();
  const inFlightRef = useRef(false);
  const runTabWatchRef = useRef<NewTaskRunTabWatch | null>(null);

  useEffect(() => () => {
    runTabWatchRef.current?.cancel();
    runTabWatchRef.current = null;
  }, [task.id]);

  // `host` is a person's choice ("Run in terminal" or the host menu);
  // absent, Rust resolves.
  const runLeaf = useCallback(async (host?: ChosenRunHost): Promise<void> => {
    if (inFlightRef.current) return;

    inFlightRef.current = true;
    setPending(true);
    runTabWatchRef.current?.cancel();
    const runTabWatch = moduleId
      ? watchNewTaskRunTab({
          taskId: task.id,
          projectId: task.project_id,
          moduleId,
        })
      : null;
    runTabWatchRef.current = runTabWatch;
    try {
      const outcome = await launchDefaultAgent(
        task.id,
        moduleId ? { projectId: task.project_id, moduleId } : undefined,
        host,
      );
      if (announceRunItemOutcome(task.id, outcome)) {
        // The ticket's running chat took the press: no new run will appear
        // for the watch to open (CDN-3634).
        runTabWatch?.cancel();
        if (runTabWatchRef.current === runTabWatch) runTabWatchRef.current = null;
      } else {
        runTabWatch?.acknowledge();
      }
    } catch (error) {
      runTabWatch?.cancel();
      if (runTabWatchRef.current === runTabWatch) runTabWatchRef.current = null;
      await refreshSubtreeRunCapabilities(task.project_id);
      toastLaunchRefusal("Agent run could not be started", error, task.id, {
        retry: () => void runLeaf(host),
        runInTerminal: () => void runLeaf("terminal"),
      }, { host });
    } finally {
      inFlightRef.current = false;
      setPending(false);
    }
  }, [moduleId, task]);

  useEffect(() => {
    if (!registerShortcut) return;
    return registerNormalRunCommand(task.id, () => void runLeaf());
  }, [registerShortcut, runLeaf, task.id]);

  return (
    <RunSplitButton
      name="Run item"
      // Neutral: the press may start a run or go to the running chat (CDN-3634).
      pendingLabel="Running…"
      pending={pending}
      onRun={() => void runLeaf()}
      onChoose={(host) => void runLeaf(host)}
      override={override}
      describedBy={chipId}
    >
      <IconPlay size={14} />
      {pending ? "Running…" : "Run"}
      <RunHostChip id={chipId} />
      {registerShortcut && shortcut && !pending ? <KeyBadge>{shortcut}</KeyBadge> : null}
    </RunSplitButton>
  );
}
