import type { AgentChatViewState, ChatHostStatus } from "../../runtime";
import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import { chatHostFailureCopy, T3_CODE_NOT_CONNECTED, T3_CODE_NOT_RUNNING } from "./chatHostFailure";
import { installBlocksChat, isAttachedLaunch, type ChatHostInstallCommand } from "./chatHostInstall";
import type { InstallProgressView } from "./chatHostInstallCopy";
import { chatTabInstallView } from "./chatTabInstallView";

/**
 * Every state a chat tab body can show. The view reports the first nine; the
 * page derives `covered` (a Ticketry overlay is open while the chat is
 * selected), `browser-development` (no second web view) and `select-failed`
 * (the select command itself was refused) and `other-server` (the run's
 * thread is on the chat server this launch does not use). A hosted chat also shows the chat
 * host's own state ahead of the view's: `host-*`, `version-mismatch` and
 * `browser-hosted` (hosted chats need the desktop app). Ahead of those,
 * `host-install` shows the install status whenever it is not installed or
 * external (D-43).
 */
export type ChatTabState =
  | AgentChatViewState
  | "covered"
  | "browser-development"
  | "select-failed"
  | "other-server"
  | "host-off"
  | "host-checking"
  | "host-unknown"
  | "host-starting"
  | "host-failed"
  | "version-mismatch"
  | "browser-hosted"
  | "host-install";

/**
 * `retry` reopens the view; `retry-host` asks the chat host to come up again;
 * `check-host` only reads the host's endpoint again and never restarts it;
 * `install` runs the install command the action names. In an attached
 * launch `check-host` is the only host action: it checks T3 Code once.
 */
export type ChatTabAction = "retry" | "retry-host" | "check-host" | "back-to-chat" | "install" | "open-remote-t3";

/** The install status a view is drawn for, when the caller knows it. */
export interface ChatTabInstallInput {
  readonly install?: ChatHostInstallStatus | null;
  readonly canOpenRemote?: boolean;
  /** The Mac that owns a remote Board chat; its unreachable state names it. */
  readonly remoteMac?: string | null;
}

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
  readonly icon: "error" | "ended" | "warning" | null;
  readonly action: {
    readonly kind: ChatTabAction;
    readonly label: string;
    /** For `install`: the command the button runs. */
    readonly command?: ChatHostInstallCommand;
  } | null;
  /** The install's progress bar, for `host-install` while it works. */
  readonly progress?: InstallProgressView | null;
}

const RETRY = { kind: "retry", label: "Retry" } as const;
const RETRY_HOST = { kind: "retry-host", label: "Retry" } as const;
const CHECK_AGAIN = { kind: "check-host", label: "Check again" } as const;

/**
 * States whose text carries a detail (a refusal reason, found and expected
 * versions, the install status) or depends on the chat host's source.
 */
type DetailedState =
  | "select-failed" | "host-failed" | "version-mismatch" | "host-install" | "host-off" | "host-unknown"
  | "host-unreachable" | "remote-version-mismatch" | "remote-version-mismatch-no-external";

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
  "other-server": {
    skeleton: false,
    message: "This chat is on the other chat server. Switch back in Settings to open it.",
    delayed: null, announcement: null, icon: "warning", action: null,
  },
  "browser-development": {
    skeleton: false, message: "Chat opens in the browser", delayed: null,
    announcement: null, icon: null, action: null,
  },
  // No action while checking: a host restart here would stop a sidecar this
  // page simply has not heard from (an Unreachable host may still be running
  // an agent turn) or replace a mismatched server.
  "host-checking": {
    skeleton: false, message: "Checking the chat host…", delayed: null,
    announcement: null, icon: null, action: null,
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

const HOST_UNREACHED = "Ticketry could not reach the chat host. Restart it, or restart Ticketry.";

/**
 * Off and host-unknown for the chat host Ticketry installs (D-51): no
 * variable named. Only unknown offers Restart chat host; Off is what a
 * refused restart publishes, so a button there would only loop.
 */
const MANAGED_HOST_VIEWS = {
  "host-off": {
    skeleton: false, message: HOST_UNREACHED, delayed: null,
    announcement: null, icon: "error", action: null,
  },
  "host-unknown": {
    skeleton: false, message: HOST_UNREACHED, delayed: null,
    announcement: null, icon: "error",
    action: { kind: "retry-host", label: "Restart chat host" },
  },
} as const satisfies Record<"host-off" | "host-unknown", ChatTabStateView>;

/** Today's Off and host-unknown text, kept for an external T3 build only. */
const EXTERNAL_HOST_VIEWS = {
  "host-off": {
    skeleton: false,
    message: "Chat host is not running. Set TICKETRY_T3_EXECUTABLE to a T3 build and restart Ticketry.",
    delayed: null, announcement: null, icon: "error", action: null,
  },
  "host-unknown": {
    skeleton: false,
    message: "Chat host status unknown: Ticketry has had no word from the chat host. Check again. If the chat host is not set up, set TICKETRY_T3_EXECUTABLE to a T3 build and restart Ticketry.",
    delayed: null, announcement: null, icon: null,
    action: { kind: "check-host", label: "Check again" },
  },
} as const satisfies Record<"host-off" | "host-unknown", ChatTabStateView>;

/**
 * An attached launch (the person's own T3 Code server): T3 Code is named,
 * and the only way out is Check again, one poll of T3 Code. Ticketry never
 * restarts that server, so nothing here says Restart chat host. Off there
 * means no server is saved: a check cannot help, Settings can.
 */
const ATTACHED_HOST_VIEWS = {
  "host-unreachable": {
    skeleton: false, message: `${T3_CODE_NOT_RUNNING} The agent may still be running.`,
    delayed: null, announcement: null, icon: "error", action: CHECK_AGAIN,
  },
  "host-off": {
    skeleton: false,
    message: T3_CODE_NOT_CONNECTED,
    delayed: null, announcement: null, icon: "error", action: null,
  },
  "host-unknown": {
    skeleton: false, message: T3_CODE_NOT_RUNNING, delayed: null,
    announcement: null, icon: "error", action: CHECK_AGAIN,
  },
} as const satisfies Record<"host-unreachable" | "host-off" | "host-unknown", ChatTabStateView>;

const HOST_UNREACHABLE: ChatTabStateView = {
  skeleton: false,
  message: "Chat host is not responding. The agent may still be running.",
  delayed: null, announcement: null, icon: "error", action: RETRY,
};

/** The owning Mac of a remote chat is unreachable: Retry checks it again. */
function remoteMacUnreachable(mac: string): ChatTabStateView {
  return {
    ...HOST_UNREACHABLE,
    message: `Ticketry can’t reach ${mac}. The chat may still be running there.`,
  };
}

function installView(install: ChatHostInstallStatus | null | undefined): ChatTabStateView {
  if (!install) return VIEWS["host-checking"];
  const view = chatTabInstallView(install);
  return {
    // The announcement is what the live region reads while the numbers after it tick.
    skeleton: false, message: view.message, delayed: null, announcement: view.live,
    icon: view.icon, progress: view.progress,
    action: view.command ? { kind: "install", ...view.command } : null,
  };
}

export const CHAT_TAB_STATES = [
  ...(Object.keys(VIEWS) as Exclude<ChatTabState, DetailedState>[]),
  "select-failed",
  "host-failed",
  "version-mismatch",
  "remote-version-mismatch",
  "remote-version-mismatch-no-external",
  "host-install",
  "host-off",
  "host-unknown",
  "host-unreachable",
] as const satisfies readonly ChatTabState[];

/**
 * The state table as data: what the tab body draws for a state. `install`
 * draws `host-install`, and an external source keeps the host copy that
 * names TICKETRY_T3_EXECUTABLE; an attached launch names T3 Code and offers
 * only Check again; otherwise the managed copy is used.
 */
export function chatTabStateView(
  state: ChatTabState,
  reason?: string | null,
  { install, canOpenRemote = true, remoteMac = null }: ChatTabInstallInput = {},
): ChatTabStateView {
  const detail = reason?.trim() || null;
  const external = install?.state === "external";
  const attached = isAttachedLaunch(install);
  if (state === "host-install") return installView(install);
  if (attached && (state === "host-off" || state === "host-unknown" || state === "host-unreachable")) {
    return ATTACHED_HOST_VIEWS[state];
  }
  if (state === "host-unreachable") return remoteMac ? remoteMacUnreachable(remoteMac) : HOST_UNREACHABLE;
  if (state === "host-off" || state === "host-unknown") {
    return (external ? EXTERNAL_HOST_VIEWS : MANAGED_HOST_VIEWS)[state];
  }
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
    const failure = chatHostFailureCopy(detail, { external, attached });
    return {
      skeleton: false,
      message: failure.message,
      delayed: null,
      announcement: null,
      icon: "error",
      action: failure.retry ? (attached ? CHECK_AGAIN : RETRY_HOST) : null,
    };
  }
  if (state === "remote-version-mismatch" || state === "remote-version-mismatch-no-external") {
    return {
      skeleton: false,
      message: detail
        ? `This version of Ticketry can’t display the chat from T3 Code on ${detail}.`
        : "This version of Ticketry can’t display the remote T3 Code chat.",
      delayed: null,
      announcement: null,
      icon: "warning",
      action: canOpenRemote && state === "remote-version-mismatch"
        ? { kind: "open-remote-t3", label: "Open in T3 Code" }
        : RETRY,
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
 * rather than checking. Before all of them, an install status that is not
 * installed or external is shown instead (D-43).
 */
export function hostedChatTabState(
  host: ChatHostStatus,
  viewState: ChatTabState,
  { checkTimedOut = false, install }: { checkTimedOut?: boolean } & ChatTabInstallInput = {},
): { state: ChatTabState; reason: string | null } {
  if (installBlocksChat(install ?? null)) return { state: "host-install", reason: null };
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
