import { useSyncExternalStore } from "react";
import type { AgentChatStateEvent, AgentChatViewsRuntime } from "../../runtime";
import type { ChatTabState } from "./chatTabStates";

/**
 * The latest chat state per run, kept page-locally: it describes a native
 * view, not server data. The page owns one selection counter; a state event
 * whose selection is older than the run's latest selection is ignored, so a
 * load that finishes after the user moved on cannot change what is drawn.
 */
export interface ChatViewStatus {
  readonly selection: number;
  readonly state: ChatTabState;
  readonly reason: string | null;
}

const LOADING: ChatViewStatus = { selection: 0, state: "loading", reason: null };

let counter = 0;
const latestSelection = new Map<string, number>();
const statuses = new Map<string, ChatViewStatus>();
const listeners = new Set<() => void>();

function publish(runId: string, status: ChatViewStatus): void {
  statuses.set(runId, status);
  for (const listener of listeners) listener();
}

/** Starts a selection: the counter increases and the run shows loading at once. */
export function beginChatSelection(runId: string): number {
  counter += 1;
  latestSelection.set(runId, counter);
  publish(runId, { selection: counter, state: "loading", reason: null });
  return counter;
}

export function isCurrentChatSelection(runId: string, selection: number): boolean {
  return latestSelection.get(runId) === selection;
}

/** Applies one host event unless a newer selection of the run has begun. */
export function recordChatState(event: AgentChatStateEvent): void {
  const latest = latestSelection.get(event.runId) ?? 0;
  if (event.selection < latest) return;
  publish(event.runId, { selection: event.selection, state: event.state, reason: null });
}

/** The select refusal for a run whose thread is on the other chat server. */
export const OTHER_SERVER_REFUSAL = "otherServer";

export function recordChatSelectFailure(
  runId: string,
  selection: number,
  reason: string,
): void {
  if (!isCurrentChatSelection(runId, selection)) return;
  // The desktop refuses a run of the other chat server with this reason.
  if (reason === OTHER_SERVER_REFUSAL) {
    publish(runId, { selection, state: "other-server", reason: null });
    return;
  }
  publish(runId, { selection, state: "select-failed", reason });
}

/** Retry and Back acknowledge at once, before the close command resolves. */
export function showChatLoading(runId: string): void {
  const selection = latestSelection.get(runId) ?? 0;
  publish(runId, { selection, state: "loading", reason: null });
}

let listening = new WeakMap<AgentChatViewsRuntime, Promise<void>>();

/**
 * Registers the one `agent-chat-state` listener before the first select: the
 * host emits a state while `agent_chat_select` is still running, so a listener
 * added afterwards could miss it.
 */
export function ensureChatStateListener(views: AgentChatViewsRuntime): Promise<void> {
  const attached = listening.get(views);
  if (attached) return attached;
  const ready = views
    .subscribeState(recordChatState)
    .then(() => undefined, (error: unknown) => {
      console.warn("[agent-chat] state events unavailable", error);
    });
  listening.set(views, ready);
  return ready;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function readChatViewStatus(runId: string): ChatViewStatus {
  return statuses.get(runId) ?? LOADING;
}

export function useChatViewState(runId: string): ChatViewStatus {
  return useSyncExternalStore(
    subscribe,
    () => readChatViewStatus(runId),
    () => readChatViewStatus(runId),
  );
}

/** Test seam: forget every selection, state and listener. */
export function resetChatViewStateForTests(): void {
  counter = 0;
  latestSelection.clear();
  statuses.clear();
  listening = new WeakMap();
}

// The host's selection counter outlives a hot update of this store: only a
// main-page load resets it. A rerun here would restart `counter` below the
// host's highest selection, and the host would drop every later select as
// stale, so an edit to this module reloads the page and both sides start
// over together. Vite finds the self-accept by reading this literal call.
if (import.meta.hot) {
  import.meta.hot.accept(() => window.location.reload());
}
