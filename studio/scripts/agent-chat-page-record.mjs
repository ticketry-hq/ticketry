import { AGENT_CHAT_PAGE_VARIABLE } from "./agent-chat-build-policy.mjs";

/**
 * Written beside the built page. `src-tauri/agent_chat_page_match.rs` reads it
 * and fails the desktop build when the page and the native shell disagree
 * about chat, so the name and both values must match that file.
 */
export const AGENT_CHAT_PAGE_RECORD = "agent-chat-page.txt";

/**
 * Records whether a production page offers chat. `chatAvailableFor` is the
 * page's own gate, given the values Vite compiles into that page.
 */
export function agentChatPageRecordPlugin({ chatAvailableFor }) {
  let offersChat = false;
  return {
    name: "ticketry-agent-chat-page-record",
    apply: "build",
    configResolved({ env }) {
      offersChat = chatAvailableFor({
        production: env.PROD,
        buildFlag: env[AGENT_CHAT_PAGE_VARIABLE],
      });
    },
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: AGENT_CHAT_PAGE_RECORD,
        source: offersChat ? "on\n" : "off\n",
      });
    },
  };
}
