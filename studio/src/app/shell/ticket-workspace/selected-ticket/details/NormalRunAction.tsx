import { boardRunDestinationLabel, useBoardRunDestinations, type BoardRunDestination } from "../../../../../features/board-sharing/boardRunDestinations";
import { launchOnBoardMac } from "../../../../../features/board-sharing/remoteRunLaunch";
import { useLaunchModuleFolder } from "../../../../../features/board-sharing/useLaunchModuleFolder";
import { useHasLiveTaskChat } from "../../../../../features/agent-chat";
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
  useRunHostChip,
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
  watchNewTaskRunTab,
  type NewTaskRunTabWatch,
} from "../../../../../features/work-items";
import type { WorkItem } from "../../../../../shared/api/types";
import { IconPlay } from "../../../../../shared/ui/icons";
import { KeyBadge } from "../../../../../shared/ui/KeyChordHint";
import { useGlobalShortcutLabel } from "../../../../navigation/useGlobalShortcutLabel";
import { toast } from "../../../../../state/clientStore";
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
  // Names the Mac while a Run on <Mac> request is pending.
  const [pendingMac, setPendingMac] = useState<string | null>(null);
  const folder = useLaunchModuleFolder(moduleId, task.id);
  const board = useBoardRunDestinations(moduleId);
  const shortcut = useGlobalShortcutLabel("normal-run-command");
  const override = useRunHostOverride();
  const hasLiveChat = useHasLiveTaskChat(task.id);
  const hostChip = useRunHostChip();
  const addByDefault = hasLiveChat && hostChip.kind === "host" && hostChip.label === "Chat";
  const chipId = useId();
  const inFlightRef = useRef(false);
  const runTabWatchRef = useRef<NewTaskRunTabWatch | null>(null);
  const remoteWatchRef = useRef<(() => void) | null>(null);

  useEffect(() => () => {
    runTabWatchRef.current?.cancel();
    runTabWatchRef.current = null;
    remoteWatchRef.current?.();
    remoteWatchRef.current = null;
  }, [task.id]);

  // `host` is a person's choice ("Run in terminal" or the host menu);
  // absent, Rust resolves.
  const runLeaf = useCallback(async (host?: ChosenRunHost, chatEnvironmentId?: string): Promise<void> => {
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
      await launchDefaultAgent(
        task.id,
        moduleId ? { projectId: task.project_id, moduleId } : undefined,
        host,
        ...(chatEnvironmentId ? [chatEnvironmentId] : []),
      );
      runTabWatch?.acknowledge();
      toast.success("Agent run started.");
    } catch (error) {
      runTabWatch?.cancel();
      if (runTabWatchRef.current === runTabWatch) runTabWatchRef.current = null;
      await refreshSubtreeRunCapabilities(task.project_id);
      toastLaunchRefusal("Agent run could not be started", error, {
        retry: () => void runLeaf(host, chatEnvironmentId),
        runInTerminal: () => void runLeaf("terminal"),
      }, chatEnvironmentId ? { host, chatEnvironmentId } : { host });
    } finally {
      inFlightRef.current = false;
      setPending(false);
    }
  }, [moduleId, task]);

  const runOn = useCallback(async (destination: BoardRunDestination, retryId?: string): Promise<void> => {
    if (inFlightRef.current) return;
    inFlightRef.current = true;
    setPending(true);
    setPendingMac(boardRunDestinationLabel(destination));
    runTabWatchRef.current?.cancel();
    try {
      const watch = await launchOnBoardMac(task.id, destination, (id) => void runOn(destination, id), retryId);
      if (watch) {
        remoteWatchRef.current?.();
        remoteWatchRef.current = watch;
      }
    } finally {
      inFlightRef.current = false;
      setPending(false);
      setPendingMac(null);
    }
  }, [task.id]);

  const startingLabel = pendingMac ? `Starting on ${pendingMac}…` : "Starting…";

  useEffect(() => {
    if (!registerShortcut) return;
    return registerNormalRunCommand(task.id, () => void folder.launch(() => void runLeaf()));
  }, [folder.launch, registerShortcut, runLeaf, task.id]);

  return (
    <>
      <RunSplitButton
        name={addByDefault ? "Add chat" : "Run item"}
        addingChat={hasLiveChat}
        pendingLabel={startingLabel}
        pending={pending || folder.pending}
        onRun={() => void folder.launch(() => void runLeaf())}
        onChoose={(host, environmentId) => void folder.launch(() => void runLeaf(host, environmentId))}
        override={override}
        boardDestinations={board.choices}
        onChooseBoard={(destination) => void runOn(destination)}
        onMenuOpen={board.refresh}
        describedBy={chipId}
      >
        <IconPlay size={14} />
        {pending ? startingLabel : addByDefault ? "Add chat" : "Run"}
        <RunHostChip id={chipId} chip={hostChip} />
        {registerShortcut && shortcut && !pending ? <KeyBadge>{shortcut}</KeyBadge> : null}
      </RunSplitButton>
      {folder.prompt}
    </>
  );
}
