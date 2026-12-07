/**
 * Agent chat: the T3 chat page for a run, shown in a "chat" tab beside the
 * run's terminal tab as a native child web view (desktop) or a link (browser
 * development). Development-gated; see docs/feature-map/agent-chat.md.
 */
export { ChatTabBody } from "./ChatTabBody";
export {
  ChatWorkspaceTab,
  chatWorkspaceTabPresentation,
  type ChatWorkspaceTabPresentation,
} from "./ChatWorkspaceTab";
export { useChatTabs } from "./useChatTabs";
export { isChatTabGateOpen } from "./chatTabGate";
export { closeChatTab } from "./closeChatTab";
