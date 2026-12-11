import type {
  ChatDevice,
  ChatServerAnswer,
  ChatServerBlocking,
  ChatServerConnection,
  ChatServerDisconnectAnswer,
  ChatServerMode,
  ChatServerRefusal,
  ChatServerRefusalCode,
  ChatServerState,
} from "./chatServerPayload";
import { parseChatHostStatus } from "./chatHostStatusPayload";
import type { ChatServerRuntime } from "./contract";
import { CHAT_NOT_BUILT } from "./desktopAgentChat";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

// The desktop's `agent_chat_server_*` commands. Every answer is narrowed
// field by field; an answer this page cannot read, or a rejected command,
// becomes a refusal. No error text is copied into a refusal or a log line:
// a rejected Connect could echo the pasted link.

const CODES: ReadonlySet<string> = new Set<ChatServerRefusalCode>([
  "unsupported", "notStarted", "notConnected", "builtInEnvironment", "environmentRequired", "storage", "workBlocks", "notAPairingLink", "noPort",
  "notAnswering", "notT3", "protocolDiffers", "linkExpiredOrUsed", "exchangeFailed", "missingScopes",
]);

/**
 * The refusal for an answer or rejection this page cannot read. There is no
 * dedicated code for it, so it reads as `storage` with the page's own sentence.
 */
export const UNREADABLE_ANSWER: ChatServerRefusal = Object.freeze({
  refused: "storage",
  message: "Ticketry could not read the chat server's answer. Try again.",
});
const UNSUPPORTED: ChatServerRefusal = Object.freeze({ refused: "unsupported" });

function record(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function mode(value: unknown): ChatServerMode | null {
  return value === "builtIn" || value === "attached" ? value : null;
}

function blocking(value: unknown): ChatServerBlocking | null {
  const payload = record(value);
  const liveRuns = count(payload?.liveRuns);
  const pendingCleanups = count(payload?.pendingCleanups);
  if (liveRuns === null || pendingCleanups === null) return null;
  return Object.freeze({ liveRuns, pendingCleanups });
}

function connection(value: unknown): ChatServerConnection | null | undefined {
  if (value === null) return null;
  const payload = record(value);
  const protocol = count(payload?.protocol);
  const serverVersion = payload?.serverVersion;
  const expiresAt = payload?.expiresAt;
  if (
    protocol === null
    || typeof serverVersion !== "string" || serverVersion.length === 0
    || typeof expiresAt !== "string" || Number.isNaN(Date.parse(expiresAt))
  ) {
    return undefined;
  }
  return Object.freeze({ serverVersion, protocol, expiresAt });
}

function parseDevice(value: unknown): ChatDevice | null {
  const row = record(value);
  const kind = mode(row?.kind);
  const saved = connection(row?.connection);
  const environmentId = row?.environmentId;
  if (!kind || saved === undefined || (environmentId !== null &&
      (typeof environmentId !== "string" || !environmentId))) return null;
  return { kind, environmentId, connection: saved, status: parseChatHostStatus(row?.status) };
}

/** One state, or null when any field is missing or malformed. */
export function parseChatServerState(value: unknown): ChatServerState | null {
  const payload = record(value);
  if (!payload) return null;
  const savedMode = mode(payload.savedMode);
  const launchMode = mode(payload.launchMode);
  const saved = connection(payload.connection);
  const work = blocking(payload.blocking);
  const overriddenBy = payload.overriddenBy;
  if (
    savedMode === null || launchMode === null || saved === undefined || work === null
    || (overriddenBy !== null && (typeof overriddenBy !== "string" || overriddenBy.length === 0))
  ) {
    return null;
  }
  const defaultChatDevice = mode(payload.defaultChatDevice);
  const rawEnvironments = payload.environments;
  const environments = Array.isArray(rawEnvironments) ? rawEnvironments.map(parseDevice) : null;
  const defaultEnvironmentId = payload.defaultEnvironmentId;
  if (defaultEnvironmentId !== undefined && defaultEnvironmentId !== null &&
      (typeof defaultEnvironmentId !== "string" || !defaultEnvironmentId)) return null;
  if (rawEnvironments !== undefined && (!defaultChatDevice || !environments ||
      environments.some((device) => device === null))) return null;
  return Object.freeze({
    ...(defaultChatDevice && environments ? {
      defaultChatDevice,
      environments: environments.filter((device) => device !== null),
      ...(defaultEnvironmentId !== undefined ? { defaultEnvironmentId } : {}),
    } : {}),
    savedMode,
    launchMode,
    connection: saved,
    hostStatus: parseChatHostStatus(payload.hostStatus),
    blocking: work,
    overriddenBy: overriddenBy as string | null,
  });
}

function refusal(payload: Record<string, unknown>): ChatServerRefusal {
  const code = payload.refused;
  if (typeof code !== "string" || !CODES.has(code)) return UNREADABLE_ANSWER;
  const message = typeof payload.message === "string" && payload.message.length > 0
    ? payload.message
    : undefined;
  const work = blocking(payload.blocking);
  return Object.freeze({
    refused: code as ChatServerRefusalCode,
    ...(message === undefined ? {} : { message }),
    ...(work === null ? {} : { blocking: work }),
  });
}

/** Narrows a read, Connect or set-mode answer: a refusal or a state. */
export function parseChatServerAnswer(value: unknown): ChatServerAnswer {
  const payload = record(value);
  if (payload && "refused" in payload) return refusal(payload);
  return parseChatServerState(value) ?? UNREADABLE_ANSWER;
}

/** Narrows Disconnect's answer: a refusal, or the state after and what was tidied. */
export function parseChatServerDisconnectAnswer(value: unknown): ChatServerDisconnectAnswer {
  const payload = record(value);
  if (payload && "refused" in payload) return refusal(payload);
  const server = parseChatServerState(payload?.server);
  if (!server || typeof payload?.removedRunServers !== "boolean") return UNREADABLE_ANSWER;
  return Object.freeze({ server, removedRunServers: payload.removedRunServers });
}

/** A rejected command: a build without chat reads unsupported; anything else unreadable. */
function rejected(command: string, error: unknown): ChatServerRefusal {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  if (text.includes(CHAT_NOT_BUILT)) return UNSUPPORTED;
  console.warn(`[chat-server] ${command} was rejected`);
  return UNREADABLE_ANSWER;
}

async function call<T>(
  invoke: DesktopInvoke,
  command: Parameters<DesktopInvoke>[0],
  args: Record<string, unknown> | undefined,
  parse: (value: unknown) => T,
): Promise<T | ChatServerRefusal> {
  let answer: unknown;
  try {
    answer = await invoke<unknown>(command, args);
  } catch (error) {
    return rejected(command, error);
  }
  return parse(answer);
}

/** The desktop's chat-server commands (agent_chat_server_* in ticketry-desktop). */
export function desktopChatServer(invoke: DesktopInvoke, listen?: DesktopRuntimeListen): ChatServerRuntime {
  return Object.freeze({
    read: () => call(invoke, "agent_chat_server_read", undefined, parseChatServerAnswer),
    connect: (link: string) =>
      call(invoke, "agent_chat_server_connect", { link }, parseChatServerAnswer),
    setMode: (next: ChatServerMode, environmentId?: string) =>
      call(invoke, "agent_chat_server_set_mode", { mode: next, ...(environmentId ? { environmentId } : {}) }, parseChatServerAnswer),
    disconnect: (environmentId?: string) =>
      call(invoke, "agent_chat_server_disconnect", environmentId ? { environmentId } : undefined, parseChatServerDisconnectAnswer),
    check: (environmentId?: string) =>
      call(invoke, "agent_chat_server_check", environmentId ? { environmentId } : undefined, parseChatServerAnswer),
    subscribeDevices: async (onChanged: () => void) =>
      listen ? listen("chat-devices-changed", onChanged) : () => {},
  });
}
