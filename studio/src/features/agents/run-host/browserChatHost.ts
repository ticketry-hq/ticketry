import { useEffect } from "react";

import { studioRuntime } from "../../../runtime";
import { createApolloStore } from "../../../shared/apollo/localState";

interface BrowserChatHostState {
  /** Whether the adapter has a chat host installed; null until it answers. */
  readonly installed: boolean | null;
}

/**
 * Browser development: whether the Rust adapter runs a chat host
 * (`TICKETRY_ADAPTER_CHAT_HOST=1`). Rust sends a Run item with no host chosen
 * to the stored default only then (D-9), so the chip follows it. A client-only
 * Apollo row; the runtime keeps the adapter's one answer.
 */
export const browserChatHostStore = createApolloStore<BrowserChatHostState>(
  "browser-chat-host",
  () => ({ installed: null }),
);

/** Whether a browser Run item goes through the adapter's chat-aware route. */
export async function browserChatHostInstalled(): Promise<boolean> {
  const runItem = studioRuntime().browserRunItem;
  const installed = runItem ? await runItem.chatHostInstalled() : false;
  browserChatHostStore.setState({ installed });
  return installed;
}

/** The adapter's chat host, read once the browser chip mounts; null while unknown. */
export function useBrowserChatHostInstalled(browser: boolean): boolean | null {
  useEffect(() => {
    if (browser) void browserChatHostInstalled();
  }, [browser]);
  return browserChatHostStore((state) => state.installed);
}
