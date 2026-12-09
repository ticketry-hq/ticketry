import { useCallback } from "react";
import { useClosingChatRuns } from "../../agent-chat";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";

/**
 * Whether Command-Left/Right and the edit-view arrows step past `tab`. A
 * chat whose close is in flight is not a place to arrive, as the pointer
 * cannot select it either; it keeps its place in the sequence so the arrows
 * still leave it from where it stands.
 */
export function skipsKeyboardArrival(
  tab: TaskWorkspaceTabIdentity,
  closing: Readonly<Record<string, true>>,
): boolean {
  return tab.kind === "chat" && tab.id in closing;
}

export function useKeyboardArrivalSkip(): (tab: TaskWorkspaceTabIdentity) => boolean {
  const closing = useClosingChatRuns();
  return useCallback((tab) => skipsKeyboardArrival(tab, closing), [closing]);
}
