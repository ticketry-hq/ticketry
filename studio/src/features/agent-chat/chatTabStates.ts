import type { AgentChatViewState } from "../../runtime";

/**
 * Every state a chat tab body can show. The host reports the first nine; the
 * page derives `covered` (a Ticketry overlay is open while the chat is
 * selected), `browser-development` (no second web view) and `select-failed`
 * (the select command itself was refused).
 */
export type ChatTabState =
  | AgentChatViewState
  | "covered"
  | "browser-development"
  | "select-failed";

export type ChatTabAction = "retry" | "back-to-chat";

export interface ChatTabStateView {
  /** Draw the chat-shaped skeleton (the live page is never drawn by Ticketry). */
  readonly skeleton: boolean;
  /** Visible text naming what happened; null when the state needs none. */
  readonly message: string | null;
  /** Text shown only after the state has lasted `afterMs`. */
  readonly delayed: { readonly afterMs: number; readonly text: string } | null;
  /** Read by screen readers when no visible message is shown yet. */
  readonly announcement: string | null;
  /** Error states carry an icon as well as text, never colour alone. */
  readonly icon: "error" | "ended" | null;
  readonly action: { readonly kind: ChatTabAction; readonly label: string } | null;
}

const RETRY = { kind: "retry", label: "Retry" } as const;

const VIEWS: Record<Exclude<ChatTabState, "select-failed">, ChatTabStateView> = {
  loading: {
    skeleton: true, message: null, delayed: null,
    announcement: "Loading this chat", icon: null, action: null,
  },
  "signing-in": {
    skeleton: true, message: null,
    delayed: { afterMs: 1000, text: "Signing in to the chat host…" },
    announcement: "Loading this chat", icon: null, action: null,
  },
  live: {
    skeleton: false, message: null, delayed: null,
    announcement: null, icon: null, action: null,
  },
  returning: {
    skeleton: true, message: null, delayed: null,
    announcement: "Returning to this chat", icon: null, action: null,
  },
  wandered: {
    skeleton: true, message: "This chat left its thread.", delayed: null,
    announcement: null, icon: null,
    action: { kind: "back-to-chat", label: "Back to this chat" },
  },
  covered: {
    skeleton: true, message: null, delayed: null,
    announcement: null, icon: null, action: null,
  },
  "host-unreachable": {
    skeleton: false,
    message: "Chat host is not responding. The agent may still be running.",
    delayed: null, announcement: null, icon: "error", action: RETRY,
  },
  "sign-in-failed": {
    skeleton: false, message: "Could not sign in to the chat host.",
    delayed: null, announcement: null, icon: "error", action: RETRY,
  },
  "thread-archived": {
    skeleton: false, message: "This chat was archived on the chat host.",
    delayed: null, announcement: null, icon: "ended", action: null,
  },
  "thread-missing": {
    skeleton: false, message: "This chat no longer exists on the chat host.",
    delayed: null, announcement: null, icon: "ended", action: null,
  },
  "browser-development": {
    skeleton: false, message: "Chat opens in the browser", delayed: null,
    announcement: null, icon: null, action: null,
  },
};

export const CHAT_TAB_STATES = [
  ...(Object.keys(VIEWS) as Exclude<ChatTabState, "select-failed">[]),
  "select-failed",
] as const satisfies readonly ChatTabState[];

/** The Phase 1 state table as data: what the tab body draws for a state. */
export function chatTabStateView(
  state: ChatTabState,
  reason?: string | null,
): ChatTabStateView {
  if (state === "select-failed") {
    return {
      skeleton: false,
      message: `Could not open this chat: ${reason?.trim() || "unknown error"}`,
      delayed: null,
      announcement: null,
      icon: "error",
      action: RETRY,
    };
  }
  return VIEWS[state];
}

/**
 * The state the body shows: an overlay over a chat that would otherwise be on
 * screen (or about to be) covers it with the skeleton; settled error and end
 * states stay as they are.
 */
export function effectiveChatTabState(
  state: ChatTabState,
  overlayOpen: boolean,
): ChatTabState {
  if (!overlayOpen) return state;
  return state === "live" ? "covered" : state;
}
