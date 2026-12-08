import type { ChatServerMode, ChatServerState } from "../../../runtime/chatServerPayload";
import {
  SERVER_COPY,
  connectedAwaitingRestart,
  connectedInUse,
  signInEnds,
  testedWith,
} from "./chatServerCopy";

/** Under this much sign-in left, the block asks for a new pairing link. */
export const EXPIRY_WARNING_MS = 7 * 24 * 60 * 60 * 1000;

export type ServerLineTone = "neutral" | "success" | "warning" | "error";

export interface ServerLine {
  readonly text: string;
  readonly tone: ServerLineTone;
}

/** What the block shows for one read state (plan section 8). */
export interface ChatServerView {
  /** The choice drawn: the saved mode, or the launch mode when an environment setting decides. */
  readonly choice: ChatServerMode;
  /** The environment setting that decides the mode; the choice is disabled. */
  readonly overriddenBy: string | null;
  readonly line: ServerLine | null;
  /** Extra warnings under the line: the version tested, the sign-in's end. */
  readonly warnings: readonly string[];
  readonly connectForm: boolean;
  readonly checkAgain: boolean;
  readonly disconnect: boolean;
}

const NOTHING = { line: null, warnings: [], connectForm: false, checkAgain: false, disconnect: false } as const;

function connectionWarnings(
  state: ChatServerState,
  pinVersion: string | null,
  now: number,
): { warnings: string[]; expiring: boolean } {
  const connection = state.connection;
  if (!connection) return { warnings: [], expiring: false };
  const warnings: string[] = [];
  if (pinVersion && connection.serverVersion !== pinVersion) warnings.push(testedWith(pinVersion));
  const left = Date.parse(connection.expiresAt) - now;
  const expiring = left < EXPIRY_WARNING_MS;
  if (expiring) warnings.push(left > 0 ? signInEnds(connection.expiresAt) : SERVER_COPY.signInExpired);
  return { warnings, expiring };
}

/** The rows for an attached launch whose host reports a problem; null when it reports none. */
function hostProblem(state: ChatServerState): Omit<ChatServerView, "choice" | "overriddenBy"> | null {
  const host = state.hostStatus;
  const connected = state.connection !== null;
  if (host.state === "failed" && host.reason === "signInExpired") {
    return { ...NOTHING, line: { text: SERVER_COPY.signInExpired, tone: "error" }, connectForm: true, disconnect: connected };
  }
  if (host.state === "failed" && host.reason === "serverChanged") {
    return {
      ...NOTHING,
      line: { text: SERVER_COPY.serverChanged, tone: "error" },
      connectForm: true,
      checkAgain: true,
      disconnect: connected,
    };
  }
  if (host.state === "unreachable") {
    return {
      ...NOTHING,
      line: { text: SERVER_COPY.notRunning, tone: "warning" },
      connectForm: !connected,
      checkAgain: true,
      disconnect: connected,
    };
  }
  return null;
}

export function chatServerView(
  state: ChatServerState,
  pinVersion: string | null,
  now: number = Date.now(),
): ChatServerView {
  if (state.overriddenBy) {
    return { choice: state.launchMode, overriddenBy: state.overriddenBy, ...NOTHING };
  }
  const base = { choice: state.savedMode, overriddenBy: null };
  if (state.savedMode === "builtIn") {
    return state.launchMode === "attached"
      ? { ...base, ...NOTHING, line: { text: SERVER_COPY.builtInAfterRestart, tone: "warning" } }
      : { ...base, ...NOTHING };
  }
  const inUse = state.launchMode === "attached";
  const problem = inUse ? hostProblem(state) : null;
  if (problem) return { ...base, ...problem };
  const connection = state.connection;
  if (!connection) return { ...base, ...NOTHING, connectForm: true };
  const { warnings, expiring } = connectionWarnings(state, pinVersion, now);
  return {
    ...base,
    ...NOTHING,
    line: {
      text: inUse ? connectedInUse(connection.serverVersion) : connectedAwaitingRestart(connection.serverVersion),
      tone: "success",
    },
    warnings,
    connectForm: expiring,
    disconnect: true,
  };
}
