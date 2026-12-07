import type { AgentChatViewState, ChatHostStatus } from "../../runtime";
import { chatHostFailureCopy } from "./chatHostFailure";

/**
 * Every state a chat tab body can show. The view reports the first nine; the
 * page derives `covered` (a Ticketry overlay is open while the chat is
 * selected), `browser-development` (no second web view) and `select-failed`
 * (the select command itself was refused). A hosted chat also shows the chat
 * host's own state ahead of the view's: `host-*`, `version-mismatch` and
 * `browser-hosted` (hosted chats need the desktop app).
 */
export type ChatTabState =
  | AgentChatViewState
  | "covered"
  | "browser-development"
  | "select-failed"
  | "host-off"
  | "host-checking"
  | "host-unknown"
  | "host-starting"
  | "host-failed"
  | "version-mismatch"
  | "browser-hosted";

/**
 * `retry` reopens the view; `retry-host` asks the chat host to come up again;
 * `check-host` only reads the host's endpoint again and never restarts it.
 */
export type ChatTabAction = "retry" | "retry-host" | "check-host" | "back-to-chat";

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
const RETRY_HOST = { kind: "retry-host", label: "Retry" } as const;

/** States whose text carries a detail (a refusal reason, or found and expected versions). */
type DetailedState = "select-failed" | "host-failed" | "version-mismatch";

const VIEWS: Record<Exclude<ChatTabState, DetailedState>, ChatTabStateView> = {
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
  "host-off": {
    skeleton: false,
    message: "Chat host is not running. Set TICKETRY_T3_EXECUTABLE to a T3 build and restart Ticketry.",
    delayed: null, announcement: null, icon: "error", action: null,
  },
  // No action while checking: a host restart here would stop a sidecar this
  // page simply has not heard from (an Unreachable host may still be running
  // an agent turn) or replace a mismatched server.
  "host-checking": {
    skeleton: false, message: "Checking the chat host…", delayed: null,
    announcement: null, icon: null, action: null,
  },
  "host-unknown": {
    skeleton: false,
    message: "Chat host status unknown: Ticketry has had no word from the chat host. Check again. If the chat host is not set up, set TICKETRY_T3_EXECUTABLE to a T3 build and restart Ticketry.",
    delayed: null, announcement: null, icon: null,
    action: { kind: "check-host", label: "Check again" },
  },
  "host-starting": {
    skeleton: true, message: null,
    delayed: { afterMs: 1000, text: "Starting the chat host…" },
    announcement: "Starting the chat host", icon: null, action: null,
  },
  "browser-hosted": {
    skeleton: false, message: "Hosted chats open in the desktop app.", delayed: null,
    announcement: null, icon: null, action: null,
  },
};

export const CHAT_TAB_STATES = [
  ...(Object.keys(VIEWS) as Exclude<ChatTabState, DetailedState>[]),
  "select-failed",
  "host-failed",
  "version-mismatch",
] as const satisfies readonly ChatTabState[];

/** The state table as data: what the tab body draws for a state. */
export function chatTabStateView(
  state: ChatTabState,
  reason?: string | null,
): ChatTabStateView {
  const detail = reason?.trim() || null;
  if (state === "select-failed") {
    return {
      skeleton: false,
      message: `Could not open this chat: ${detail ?? "unknown error"}`,
      delayed: null,
      announcement: null,
      icon: "error",
      action: RETRY,
    };
  }
  if (state === "host-failed") {
    const failure = chatHostFailureCopy(detail);
    return {
      skeleton: false,
      message: failure.message,
      delayed: null,
      announcement: null,
      icon: "error",
      action: failure.retry ? RETRY_HOST : null,
    };
  }
  if (state === "version-mismatch") {
    return {
      skeleton: false,
      message: `Chat host version does not match${detail ? `: ${detail}` : ""}. Install the expected T3 build and restart Ticketry.`,
      delayed: null,
      announcement: null,
      icon: "error",
      action: null,
    };
  }
  return VIEWS[state];
}

/**
 * A hosted chat's state: the chat host's own state comes first (version
 * mismatch, failed, off, unreachable, then starting or not yet known), and
 * only a ready host lets the view's state through. A status still unknown
 * once the page has waited `CHAT_HOST_CHECK_TIMEOUT_MS` reads as unknown
 * rather than checking.
 */
export function hostedChatTabState(
  host: ChatHostStatus,
  viewState: ChatTabState,
  { checkTimedOut = false }: { checkTimedOut?: boolean } = {},
): { state: ChatTabState; reason: string | null } {
  switch (host.state) {
    case "versionMismatch":
      return {
        state: "version-mismatch",
        reason: host.found && host.expected
          ? `found ${host.found}, expected ${host.expected}`
          : null,
      };
    case "failed":
      return { state: "host-failed", reason: host.reason };
    case "off":
      return { state: "host-off", reason: null };
    case "unreachable":
      return { state: "host-unreachable", reason: null };
    case "starting":
      return { state: "host-starting", reason: null };
    case "unknown":
      return { state: checkTimedOut ? "host-unknown" : "host-checking", reason: null };
    case "ready":
      return { state: viewState, reason: null };
  }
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
