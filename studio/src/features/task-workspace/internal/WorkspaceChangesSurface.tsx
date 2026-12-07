import { useCallback } from "react";
import { isScratchBucket } from "../../agents/terminal";
import { ModuleVersionControl, TaskWorktreeChanges } from "../../agents/worktrees";
import { useModalStore } from "../../../shared/modal/modalStore";
import {
  openModuleChangesWorkspace,
  openTaskChangesWorkspace,
  useChangesCheckoutSelection,
} from "./openChangesWorkspace";

/** The workspace's Changes surface: module version control or a worktree diff. */
export function WorkspaceChangesSurface({
  bucket,
  moduleId,
  active,
}: {
  bucket: string;
  moduleId: string | null;
  active: boolean;
}) {
  const pushModal = useModalStore((state) => state.pushModal);
  const selectedChangesTaskId = useChangesCheckoutSelection(
    (state) => moduleId ? state.taskIdByModule[moduleId] : undefined,
  );
  // Only the module's scratch bucket follows the remembered checkout; a
  // ticket's bucket always reviews that ticket's own worktree.
  const changesTaskId = isScratchBucket(bucket)
    ? selectedChangesTaskId ?? null
    : bucket;
  const openModuleChanges = useCallback(() => {
    if (moduleId) openModuleChangesWorkspace(moduleId);
  }, [moduleId]);
  const openTaskChanges = useCallback((taskId: string) => {
    if (moduleId) openTaskChangesWorkspace(moduleId, taskId);
  }, [moduleId]);

  return (
    <div
      tabIndex={-1}
      data-testid="workspace-changes-surface"
      className={active ? "absolute inset-0" : "hidden"}
    >
      {changesTaskId === null && moduleId ? (
        <ModuleVersionControl
          moduleId={moduleId}
          active={active}
          onOpenModule={openModuleChanges}
          onOpenTask={openTaskChanges}
        />
      ) : (
        <TaskWorktreeChanges
          taskId={changesTaskId ?? bucket}
          moduleId={moduleId}
          active={active}
          onOpenModule={openModuleChanges}
          onOpenTask={openTaskChanges}
          onResolveConflicts={(request) => pushModal({
            type: "agent-picker",
            payload: { mode: "instant", ...request },
          })}
        />
      )}
    </div>
  );
}
