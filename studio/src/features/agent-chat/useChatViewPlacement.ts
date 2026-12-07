import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import type { AgentChatViewsRuntime } from "../../runtime";
import { clippedNativeTerminalFrame } from "../agents/terminal";
import {
  beginChatSelection,
  ensureChatStateListener,
  isCurrentChatSelection,
  readChatViewStatus,
  recordChatSelectFailure,
  showChatLoading,
  useChatViewState,
} from "./useChatViewState";
import { usePageVisible } from "./usePageVisible";

function failureReason(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "the chat host refused the request";
}

/**
 * Selects, places and deselects the run's native chat view while its tab is
 * selected. The host decides visibility; this hook only reports intent and the
 * tab body's rectangle (logical CSS px, coalesced per animation frame, the
 * same frame the native terminal sends). Every select takes a new selection.
 */
export function useChatViewPlacement({
  runId,
  selected,
  hostRef,
  views,
  takeFocus = true,
}: {
  runId: string;
  /** The chat tab is the selected tab of the active workspace. */
  selected: boolean;
  hostRef: RefObject<HTMLElement | null>;
  views: AgentChatViewsRuntime | undefined;
  /**
   * False while a keyboard row move only previews the chat: it is shown but
   * the keyboard stays in the list. Turning true (the chat is engaged) moves
   * focus in for the same selection.
   */
  takeFocus?: boolean;
}): { reopen: () => void } {
  const pageVisible = usePageVisible();
  const [attempt, setAttempt] = useState(0);
  const selectionRef = useRef(0);
  const focusedSelectionRef = useRef(0);
  const active = selected && pageVisible && views !== undefined;
  const status = useChatViewState(runId);

  useEffect(() => {
    const host = hostRef.current;
    if (!active || !views || !host) return;
    const selection = beginChatSelection(runId);
    selectionRef.current = selection;
    // Cleanup can run while the first state listener is still registering;
    // a select sent after its own deselect would leave the host with a
    // selection no tab owns.
    let disposed = false;
    let selectedOnHost = false;
    let frameRequest = 0;
    const place = () => {
      frameRequest = 0;
      if (disposed || !selectedOnHost || !isCurrentChatSelection(runId, selection)) return;
      const frame = clippedNativeTerminalFrame(host);
      if (!frame) return;
      void views.place(runId, frame).catch((error: unknown) => {
        console.warn("[agent-chat] place failed", error);
      });
    };
    const schedulePlace = () => {
      if (frameRequest) return;
      frameRequest = requestAnimationFrame(place);
    };
    void ensureChatStateListener(views)
      .then(() => {
        if (disposed || !isCurrentChatSelection(runId, selection)) return;
        return views.select(runId, selection).then(() => {
          if (disposed) return;
          selectedOnHost = true;
          place();
        });
      })
      .catch((error: unknown) => {
        if (!disposed) recordChatSelectFailure(runId, selection, failureReason(error));
      });
    const observer = typeof ResizeObserver === "undefined"
      ? null
      : new ResizeObserver(schedulePlace);
    observer?.observe(host);
    window.addEventListener("resize", schedulePlace);
    window.addEventListener("scroll", schedulePlace, true);
    return () => {
      disposed = true;
      observer?.disconnect();
      window.removeEventListener("resize", schedulePlace);
      window.removeEventListener("scroll", schedulePlace, true);
      if (frameRequest) cancelAnimationFrame(frameRequest);
      void views.deselect(runId, selection).catch(() => {});
    };
  }, [active, attempt, hostRef, runId, views]);

  // Focus moves into the chat once per selection, unless the selection is a
  // keyboard preview. The host reports live only once it has shown the view,
  // and keeps a request that reaches a view it has hidden again (an overlay)
  // until it shows it.
  useEffect(() => {
    if (!active || !views || !takeFocus || status.state !== "live") return;
    if (status.selection !== selectionRef.current) return;
    if (focusedSelectionRef.current === status.selection) return;
    focusedSelectionRef.current = status.selection;
    void views.focus(runId).catch(() => {});
  }, [active, runId, status.selection, status.state, takeFocus, views]);

  // Retry and "Back to this chat": close the view, then select afresh.
  const reopen = useCallback(() => {
    if (!views) return;
    showChatLoading(runId);
    const before = readChatViewStatus(runId).selection;
    void views
      .close(runId)
      .catch(() => {})
      .then(() => {
        if (readChatViewStatus(runId).selection === before) {
          setAttempt((value) => value + 1);
        }
      });
  }, [runId, views]);

  return { reopen };
}
