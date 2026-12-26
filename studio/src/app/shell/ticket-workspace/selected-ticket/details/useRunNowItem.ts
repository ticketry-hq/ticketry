import { useCallback, useEffect, type ReactNode } from "react";
import { useLaunchModuleFolder } from "../../../../../features/board-sharing/useLaunchModuleFolder";
import type { IssueType, State, WorkItem } from "../../../../../shared/api/types";
import {
  isRunNowEligible,
  registerRunNowCommand,
  startRunNow,
  useRunNowPending,
  useRunNowTransitions,
} from "../../../../../features/work-items";
import { useGlobalShortcutLabel } from "../../../../navigation/useGlobalShortcutLabel";

export interface RunNowItem {
  readonly pending: boolean;
  readonly shortcut: string | null;
  readonly run: () => void;
}

/**
 * Run now for the ticket's actions menu, and its shortcut. `item` is null
 * where the ticket cannot skip planning; `prompt` is the Module folder step.
 */
export function useRunNowItem(
  item: WorkItem, moduleId: string | null, states: readonly State[], issueTypes: readonly IssueType[],
): { readonly item: RunNowItem | null; readonly prompt: ReactNode } {
  const issueType = issueTypes.find((candidate) => candidate.id === item.issue_type);
  const currentState = states.find((candidate) => candidate.id === item.state);
  const transitions = useRunNowTransitions(
    item.project_id,
    item.issue_type,
    issueType?.name === "Story" && currentState?.name === "Ideas",
  );
  const pending = useRunNowPending(item.id);
  const folder = useLaunchModuleFolder(moduleId, item.id);
  const shortcut = useGlobalShortcutLabel("run-now");
  const eligible = isRunNowEligible(item, states, issueTypes, transitions);
  const launchFolder = folder.launch;
  const run = useCallback(
    () => void launchFolder(() => startRunNow(item, moduleId)),
    [item, launchFolder, moduleId],
  );
  // The shortcut takes the item's path, Module folder step included.
  useEffect(() => {
    if (!eligible) return;
    return registerRunNowCommand(item.id, run);
  }, [eligible, item.id, run]);

  return {
    item: eligible ? { pending: pending || folder.pending, shortcut: shortcut ?? null, run } : null,
    prompt: folder.prompt,
  };
}
