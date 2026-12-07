import { useSyncExternalStore } from "react";

/**
 * Chat tabs the user closed in this page. Closing a chat tab closes only its
 * view; the run and its terminal keep going. The set is never persisted, so a
 * reload offers the chat tab again while the run still has a thread.
 */
let dismissed: ReadonlySet<string> = new Set();
const listeners = new Set<() => void>();

export function dismissChatTab(runId: string): void {
  if (dismissed.has(runId)) return;
  dismissed = new Set([...dismissed, runId]);
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const snapshot = () => dismissed;

export function useDismissedChatTabs(): ReadonlySet<string> {
  return useSyncExternalStore(subscribe, snapshot, snapshot);
}

/** Test seam. */
export function resetChatTabDismissalsForTests(): void {
  dismissed = new Set();
}
