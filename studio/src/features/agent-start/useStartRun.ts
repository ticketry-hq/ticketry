import { useCallback, useEffect, useRef, useState } from "react";
import type { LaunchPick } from "../../runtime/launchOptions";
import type { WorkItem } from "../../shared/api/types";
import { toast } from "../../state/clientStore";
import { toastLaunchRefusal } from "../agents/launch-refusal";
import { launchDefaultAgent, type ChosenRunHost } from "../agents/terminal";
import { boardRunDestinationLabel, type BoardRunDestination } from "../board-sharing/boardRunDestinations";
import { launchOnBoardMac } from "../board-sharing/remoteRunLaunch";
import { useLaunchModuleFolder } from "../board-sharing/useLaunchModuleFolder";
import { refreshSubtreeRunCapabilities } from "../settings";
import { watchNewTaskRunTab, type NewTaskRunTabWatch } from "../work-items";
import { clearStartDraft, editStartDraft, readStartDraft } from "./startDraft";

/** One start, fixed when it was pressed, so a retry repeats exactly it. */
export interface StartRequest {
  readonly pick: LaunchPick;
  /** Absent, Rust resolves the saved or stored one. */
  readonly host?: ChosenRunHost;
  readonly chatEnvironmentId?: string;
  /** Another Board Mac; absent, this one. */
  readonly destination?: BoardRunDestination;
}

/**
 * Starts an agent on a ticket, here or on another Mac. The draft survives a
 * refused start and is cleared by one that went through.
 */
export function useStartRun(task: WorkItem, moduleId: string) {
  const folder = useLaunchModuleFolder(moduleId, task.id);
  const tabWatch = useRef<NewTaskRunTabWatch | null>(null);
  const remoteWatch = useRef<(() => void) | null>(null);
  const [startingOn, setStartingOn] = useState<string | null>(null);

  useEffect(() => () => {
    tabWatch.current?.cancel();
    tabWatch.current = null;
    remoteWatch.current?.();
    remoteWatch.current = null;
  }, [task.id]);

  const startHere = useCallback(async (request: StartRequest): Promise<void> => {
    const { pick, host, chatEnvironmentId } = request;
    tabWatch.current?.cancel();
    const watch = watchNewTaskRunTab({ taskId: task.id, projectId: task.project_id, moduleId });
    tabWatch.current = watch;
    const picked = Object.keys(pick).length > 0;
    const extra: [chatEnvironmentId?: string, pick?: LaunchPick] = picked
      ? [chatEnvironmentId, pick] : chatEnvironmentId ? [chatEnvironmentId] : [];
    try {
      await launchDefaultAgent(
        task.id,
        { projectId: task.project_id, moduleId },
        host,
        ...extra,
      );
      watch.acknowledge();
      clearStartDraft(task.id);
      toast.success("Agent run started.");
    } catch (error) {
      watch.cancel();
      if (tabWatch.current === watch) tabWatch.current = null;
      await refreshSubtreeRunCapabilities(task.project_id);
      toastLaunchRefusal("Agent run could not be started", error, {
        retry: () => startRef.current(request),
        runInTerminal: () => startRef.current({ ...request, host: "terminal" }),
      }, chatEnvironmentId ? { host, chatEnvironmentId } : { host });
    }
  }, [moduleId, task.id, task.project_id]);

  const startThere = useCallback(async (
    request: StartRequest, destination: BoardRunDestination, retryId?: string,
  ): Promise<void> => {
    tabWatch.current?.cancel();
    const picked = Object.keys(request.pick).length > 0;
    const watch = await launchOnBoardMac(
      task.id, destination,
      (id) => void runRef.current(request, () => startThere(request, destination, id)),
      retryId,
      { ...(picked ? { pick: request.pick } : {}), onLaunched: () => clearStartDraft(task.id) },
    );
    if (watch) {
      remoteWatch.current?.();
      remoteWatch.current = watch;
    }
  }, [task.id]);

  const run = useCallback(async (request: StartRequest, launch: () => Promise<void>): Promise<void> => {
    if (readStartDraft(task.id).starting) return;
    editStartDraft(task.id, { starting: request.pick.justChat ? "chat" : "run" });
    setStartingOn(request.destination ? boardRunDestinationLabel(request.destination) : null);
    try {
      await launch();
    } finally {
      editStartDraft(task.id, { starting: undefined });
      setStartingOn(null);
    }
  }, [task.id]);
  const runRef = useRef(run);
  runRef.current = run;

  const launchFolder = folder.launch;
  const start = useCallback((request: StartRequest): void => {
    const { destination } = request;
    // The other Mac checks its own Module folder.
    if (destination) void run(request, () => startThere(request, destination));
    else void launchFolder(() => void run(request, () => startHere(request)));
  }, [launchFolder, run, startHere, startThere]);
  const startRef = useRef(start);
  startRef.current = start;

  return { start, preparing: folder.pending, prompt: folder.prompt, startingOn };
}
