import type {
  AgentChatFrame,
  AgentChatRuntime,
  AgentChatStateEvent,
  ChatHostStatus,
} from "./contract";
import {
  parseAgentChatEndpoint,
  parseAgentChatStateEvent,
} from "./agentChatEndpoint";
import {
  CHAT_HOST_READY,
  CHAT_HOST_UNKNOWN,
  parseChatHostStatus,
} from "./chatHostStatusPayload";
import { desktopChatHostInstall } from "./desktopChatHostInstall";
import { desktopChatServer } from "./desktopChatServer";
import { desktopPhoneAccess } from "./desktopPhoneAccess";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

/** Refusals that mean there is no host here to restart: Off, not a failure. */
const NO_CHAT_HOST = "no supervised chat host is running";
/** The stub sentence of a desktop build without agent chat (unavailable.rs). */
export const CHAT_NOT_BUILT = "agent chat is not part of this build";

/**
 * The host reports its status when it starts and on each change; there is no
 * read for it. A page that loads later asks for the endpoint instead, which
 * the desktop serves only while the host is Ready, so it learns Ready or
 * nothing ("unknown") until the next change.
 */
async function subscribeHostStatus(
  invoke: DesktopInvoke,
  listen: DesktopRuntimeListen | undefined,
  listener: (status: ChatHostStatus) => void,
): Promise<() => void> {
  let heard = false;
  const release = listen
    ? await listen("chat-host-status", (event) => {
      heard = true;
      listener(parseChatHostStatus(event.payload));
    })
    : () => {};
  invoke<unknown>("agent_chat_endpoint").then(
    (endpoint) => {
      if (!heard) listener(endpoint ? CHAT_HOST_READY : CHAT_HOST_UNKNOWN);
    },
    () => {
      if (!heard) listener(CHAT_HOST_UNKNOWN);
    },
  );
  return release;
}

async function restartHost(invoke: DesktopInvoke): Promise<boolean> {
  try {
    await invoke<void>("agent_chat_host_restart");
    return true;
  } catch (error) {
    const text = String(error);
    if (text.includes(NO_CHAT_HOST) || text.includes(CHAT_NOT_BUILT)) return false;
    throw error;
  }
}

/** The desktop host's chat view commands (agent_chat_* in ticketry-desktop). */
export function desktopAgentChat(
  invoke: DesktopInvoke,
  listen?: DesktopRuntimeListen,
): AgentChatRuntime {
  const views = Object.freeze({
    select: (runId: string, selection: number) =>
      invoke<void>("agent_chat_select", { runId, selection }),
    place: (runId: string, frame: AgentChatFrame) =>
      invoke<void>("agent_chat_place", { runId, frame }),
    deselect: (runId: string, selection: number) =>
      invoke<void>("agent_chat_deselect", { runId, selection }),
    setOverlay: (open: boolean) =>
      invoke<void>("agent_chat_set_overlay", { open }),
    focus: (runId: string) => invoke<void>("agent_chat_focus", { runId }),
    close: (runId: string) => invoke<void>("agent_chat_close", { runId }),
    subscribeState: async (listener: (event: AgentChatStateEvent) => void) => {
      if (!listen) return () => {};
      return listen("agent-chat-state", (event) => {
        const parsed = parseAgentChatStateEvent(event.payload);
        if (parsed) listener(parsed);
      });
    },
  });
  return Object.freeze({
    endpoint: async () =>
      parseAgentChatEndpoint(await invoke<unknown>("agent_chat_endpoint")),
    subscribeHostStatus: (listener: (status: ChatHostStatus) => void) =>
      subscribeHostStatus(invoke, listen, listener),
    restartHost: () => restartHost(invoke),
    phone: desktopPhoneAccess(invoke, listen),
    install: desktopChatHostInstall(invoke, listen),
    server: desktopChatServer(invoke, listen),
    views,
    remoteViews: Object.freeze({
      ...views,
      openInT3: (runId: string) => invoke<void>("agent_chat_open_remote_in_t3", { runId }),
    }),
  });
}
