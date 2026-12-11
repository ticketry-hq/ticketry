import { TEMP_TASK_ID } from "../agents/types";
import { getModuleFolder } from "../module-links";
import { getModulesSnapshot, getProjectsSnapshot, useStudioStore } from "../projects";
import { useClientStore } from "../workspace-state";
import {
  readStudioWorkspaceTargets, replaceStudioWorkspaceTargets, type StudioWorkspaceTarget,
} from "../workspace-state/studioWorkspaceTarget";
import { clearRecentModule, readTaskSelections, replaceTaskSelections, writeRecentModule } from "../../state/persistence";

export interface ResumePoint {
  projectId: string;
  moduleId: string | null;
  selectedTicketByModule: Record<string, string>;
  activeTabByTicket: Record<string, StudioWorkspaceTarget>;
}

function ticketBucket(id: string): boolean {
  return id !== TEMP_TASK_ID && /^[\w-]{1,128}$/.test(id);
}

export function captureResumePoint(): ResumePoint | null {
  const { selectedProjectId } = useStudioStore.getState();
  if (!selectedProjectId) return null;
  const { selectedModuleId, selectedTaskId } = useClientStore.getState();
  return localResumePoint(selectedProjectId, selectedModuleId, selectedTaskId);
}

/** The point this Mac's own stored navigation describes, read before or after startup. */
export function localResumePoint(
  projectId: string, moduleId: string | null, selectedTaskId: string | null = null,
): ResumePoint {
  const selections = readTaskSelections();
  if (moduleId && selectedTaskId && ticketBucket(selectedTaskId)) {
    selections[moduleId] = selectedTaskId;
  }
  return {
    projectId,
    moduleId,
    selectedTicketByModule: Object.fromEntries(Object.entries(selections)
      .filter(([, id]) => ticketBucket(id)).slice(-100)),
    activeTabByTicket: Object.fromEntries(Object.entries(readStudioWorkspaceTargets())
      .filter(([bucket]) => ticketBucket(bucket)).slice(-100)),
  };
}

export function parseResumePoint(value: unknown): ResumePoint | null {
  if (!value || typeof value !== "object") return null;
  const point = value as Partial<ResumePoint>;
  if (typeof point.projectId !== "string" ||
      (point.moduleId != null && typeof point.moduleId !== "string") ||
      !point.selectedTicketByModule || typeof point.selectedTicketByModule !== "object" ||
      Array.isArray(point.selectedTicketByModule) ||
      !point.activeTabByTicket || typeof point.activeTabByTicket !== "object" ||
      Array.isArray(point.activeTabByTicket)) return null;
  return { ...point, moduleId: point.moduleId ?? null } as ResumePoint;
}

export async function adoptResumePoint(point: ResumePoint, isCurrent: () => boolean): Promise<boolean> {
  if (!isCurrent() || !getProjectsSnapshot().some(({ id }) => id === point.projectId)) return false;
  // Conversations stay on their Mac: the point never carries them, so a
  // module whose ticket the point does not name keeps its local selection.
  const localOnlySelections = Object.fromEntries(Object.entries(readTaskSelections())
    .filter(([, id]) => !ticketBucket(id)));
  replaceTaskSelections({ ...localOnlySelections, ...point.selectedTicketByModule });
  const localOnlyTargets = Object.fromEntries(Object.entries(readStudioWorkspaceTargets())
    .filter(([bucket]) => !ticketBucket(bucket)));
  replaceStudioWorkspaceTargets({ ...localOnlyTargets, ...point.activeTabByTicket });
  if (point.moduleId && getModuleFolder(point.moduleId)) writeRecentModule(point.moduleId);
  else clearRecentModule();
  const previouslySelected = useStudioStore.getState().selectedProjectId;
  await useStudioStore.getState().selectProject(point.projectId, { isCurrent });
  if (!isCurrent()) return false;
  const workspace = useClientStore.getState();
  if (point.moduleId && workspace.selectedModuleId !== point.moduleId &&
      getModuleFolder(point.moduleId) &&
      getModulesSnapshot(point.projectId).some(({ id }) => id === point.moduleId)) {
    await workspace.selectModule(point.moduleId, { isCurrent });
  } else if (point.moduleId === workspace.selectedModuleId && point.moduleId &&
      previouslySelected === point.projectId) {
    // Resolve the remembered ticket against the ordinary module tree.
    await workspace.selectModule(point.moduleId, { isCurrent });
  } else if (!point.moduleId && workspace.selectedModuleId) {
    workspace.deselectModule();
  }
  if (!isCurrent()) return false;
  useStudioStore.getState().setView("backlog");
  const selected = useClientStore.getState().selectedTaskId;
  // The point carries ticket tabs only; a local Conversation restores itself.
  if (selected && ticketBucket(selected)) useClientStore.getState().requestResumeRestoration(selected);
  return true;
}
