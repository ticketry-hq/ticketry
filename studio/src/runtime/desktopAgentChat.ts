import type {
  AgentChatFrame,
  AgentChatRuntime,
  AgentChatStateEvent,
} from "./contract";
import {
  parseAgentChatEndpoint,
  parseAgentChatStateEvent,
} from "./agentChatEndpoint";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

/** The desktop host's chat view commands (agent_chat_* in ticketry-desktop). */
export function desktopAgentChat(
  invoke: DesktopInvoke,
  listen?: DesktopRuntimeListen,
): AgentChatRuntime {
  return Object.freeze({
    endpoint: async () =>
      parseAgentChatEndpoint(await invoke<unknown>("agent_chat_endpoint")),
    views: Object.freeze({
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
    }),
  });
}
