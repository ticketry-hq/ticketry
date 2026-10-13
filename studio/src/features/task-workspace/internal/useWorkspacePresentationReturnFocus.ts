import { useEffect, useRef } from "react";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";

/** Full-sidebar conversation entry and return focus the current terminal. */
export function useWorkspacePresentationReturnFocus({
  enabled, focusAuthorized, conversationEntry, activeTab, requestTerminalFocus,
}: {
  enabled: boolean;
  focusAuthorized: boolean;
  conversationEntry: boolean;
  activeTab: TaskWorkspaceTabIdentity;
  requestTerminalFocus: (tab: TaskWorkspaceTabIdentity) => void;
}) {
  const wasAuthorizedRef = useRef(focusAuthorized);
  useEffect(() => {
    const returned = focusAuthorized && !wasAuthorizedRef.current;
    wasAuthorizedRef.current = focusAuthorized;
    if ((!returned && !conversationEntry) || !enabled || !focusAuthorized || activeTab.kind !== "terminal") return;
    // The request binds this current target to its entry/intent before the
    // terminal adapter waits for reveal or native input ownership.
    requestTerminalFocus(activeTab);
  }, [activeTab.kind, activeTab.kind === "terminal" ? activeTab.id : null,
    enabled, focusAuthorized, conversationEntry, requestTerminalFocus]);
}
