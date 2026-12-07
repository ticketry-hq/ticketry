import { useEffect, useSyncExternalStore, type RefObject } from "react";
import type { AgentChatViewsRuntime } from "../../runtime";
import {
  modalOcclusionActive,
  useModalOcclusionActive,
  WEBVIEW_OVERLAY_SELECTOR,
} from "../agents/terminal";

/**
 * One window-level owner of `agent_chat_set_overlay`. A native chat view draws
 * above the page, so any Ticketry overlay must hide it: the modal stack and
 * dialogs, plus any menu, listbox, tooltip or popover that overlaps a
 * selected chat body. Module Manager and the configuration overlays make the
 * workspace inactive instead, so the chat body is unselected and the view is
 * deselected rather than covered. Only transitions are sent, one at a time in
 * the order they happened; when the last selected chat body goes away an open
 * overlay is reported closed so the next selection can show.
 */
const hosts = new Map<symbol, RefObject<HTMLElement | null>>();
let overlayOpen = false;
let views: AgentChatViewsRuntime | null = null;
let releaseObservers: (() => void) | null = null;
// Each update waits for the one before it: the host runs commands
// concurrently, so an open and a close sent back to back could land in the
// wrong order and leave the host's overlay stuck open.
let pending: Promise<void> = Promise.resolve();
const listeners = new Set<() => void>();

// The terminal-to-terminal transition shield lies over the body, not over
// the page above a chat, so it never counts as an overlay.
const IGNORED_OVERLAY = '[data-testid="native-viewer-transition-shield"]';

function overlaps(a: DOMRect, b: DOMRect): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

function domOverlayCoversChat(): boolean {
  const overlays = Array.from(document.querySelectorAll(WEBVIEW_OVERLAY_SELECTOR))
    .filter((element) => !element.matches(IGNORED_OVERLAY))
    .filter((element) => !element.parentElement?.closest(WEBVIEW_OVERLAY_SELECTOR));
  if (overlays.length === 0) return false;
  const chatRects = [...hosts.values()]
    .map((ref) => ref.current?.getBoundingClientRect())
    .filter((rect): rect is DOMRect => rect !== undefined);
  return overlays.some((overlay) => {
    const rect = overlay.getBoundingClientRect();
    return chatRects.some((chat) => overlaps(rect, chat));
  });
}

function send(open: boolean): void {
  if (overlayOpen === open) return;
  overlayOpen = open;
  const runtime = views;
  pending = pending
    .then(() => runtime?.setOverlay(open))
    .catch((error: unknown) => {
      console.warn("[agent-chat] overlay update failed", error);
    });
  for (const listener of listeners) listener();
}

function recompute(): void {
  send(hosts.size > 0 && (modalOcclusionActive() || domOverlayCoversChat()));
}

function observeDocument(): () => void {
  const observer = new MutationObserver(recompute);
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["aria-modal", "role", "data-native-terminal-overlay", "hidden"],
  });
  window.addEventListener("resize", recompute);
  return () => {
    observer.disconnect();
    window.removeEventListener("resize", recompute);
  };
}

function register(
  token: symbol,
  host: RefObject<HTMLElement | null>,
  runtime: AgentChatViewsRuntime,
): () => void {
  views = runtime;
  hosts.set(token, host);
  releaseObservers ??= observeDocument();
  recompute();
  return () => {
    hosts.delete(token);
    if (hosts.size > 0) {
      recompute();
      return;
    }
    releaseObservers?.();
    releaseObservers = null;
    send(false);
  };
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const snapshot = () => overlayOpen;

/**
 * Registers a selected chat body with the overlay owner and returns whether
 * an overlay currently covers the chat (the page-derived Covered state).
 */
export function useChatOverlayOcclusion({
  hostRef,
  selected,
  views: runtime,
}: {
  hostRef: RefObject<HTMLElement | null>;
  selected: boolean;
  views: AgentChatViewsRuntime | undefined;
}): boolean {
  const modalActive = useModalOcclusionActive();
  useEffect(() => {
    if (!selected || !runtime) return;
    return register(Symbol("agent-chat-body"), hostRef, runtime);
  }, [hostRef, runtime, selected]);
  useEffect(recompute, [modalActive]);
  const open = useSyncExternalStore(subscribe, snapshot, snapshot);
  return selected && open;
}

/** Test seam. */
export function resetChatOverlayForTests(): void {
  releaseObservers?.();
  releaseObservers = null;
  hosts.clear();
  overlayOpen = false;
  views = null;
  pending = Promise.resolve();
}
