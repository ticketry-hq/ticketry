import type { ChatHostInstallRuntime } from "./contract";
import {
  parseChatHostInstallAnswer,
  parseChatHostInstallStatus,
  type ChatHostInstallStatus,
} from "./chatHostInstallPayload";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

/**
 * Reads the status once the listener is registered, then relays each
 * `chat-host-install` event. An event that arrives first wins over the read.
 */
async function subscribe(
  invoke: DesktopInvoke,
  listen: DesktopRuntimeListen | undefined,
  listener: (status: ChatHostInstallStatus) => void,
): Promise<() => void> {
  let heard = false;
  const release = listen
    ? await listen("chat-host-install", (event) => {
      heard = true;
      listener(parseChatHostInstallStatus(event.payload));
    })
    : () => {};
  invoke<unknown>("agent_chat_host_install_status").then(
    (status) => {
      if (!heard) listener(parseChatHostInstallStatus(status));
    },
    () => {},
  );
  return release;
}

/** The desktop's chat host install commands (agent_chat_host_install_* in ticketry-desktop). */
export function desktopChatHostInstall(
  invoke: DesktopInvoke,
  listen?: DesktopRuntimeListen,
): ChatHostInstallRuntime {
  const answer = async (command: Parameters<DesktopInvoke>[0]) =>
    parseChatHostInstallAnswer(await invoke<unknown>(command));
  return Object.freeze({
    status: async () => parseChatHostInstallStatus(await invoke<unknown>("agent_chat_host_install_status")),
    subscribe: (listener: (status: ChatHostInstallStatus) => void) => subscribe(invoke, listen, listener),
    install: () => answer("agent_chat_host_install"),
    cancel: () => answer("agent_chat_host_install_cancel"),
    installFromFile: () => answer("agent_chat_host_install_from_file"),
    reinstall: () => answer("agent_chat_host_reinstall"),
  });
}
