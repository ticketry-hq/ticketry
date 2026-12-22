/**
 * Agent chat: the T3 chat page for a run, shown in a "chat" tab as a native
 * child web view (desktop) or a link (browser). A hosted chat is its own
 * Conversation; a development thread map adds a chat tab beside a terminal
 * run's tab. See docs/feature-map/agent-chat.md.
 */
export { ChatTabBody } from "./ChatTabBody";
export {
  ChatWorkspaceTab,
  chatWorkspaceTabPresentation,
  type ChatWorkspaceTabPresentation,
} from "./ChatWorkspaceTab";
export { useChatTabs } from "./useChatTabs";
export { NO_CHAT_TABS, type ChatTab, type ChatTabs } from "./chatTabModel";
export { chatAvailable, devThreadsMapEnabled } from "./chatTabGate";
export {
  checkChatHostAgain,
  currentChatHostStatus,
  retryChatHost,
  startChatHostStatus,
  useChatHostCheckTimedOut,
  useChatHostStatus,
} from "./chatHostStatus";
export {
  chatTabStateView,
  hostedChatTabState,
  type ChatTabStateView,
} from "./chatTabStates";
export {
  attachedHostNeedsSettings,
  attachedHostSentence,
  T3_CODE_NOT_RUNNING,
} from "./chatHostFailure";
export {
  attachedLaunchNow,
  chatHostInstallRuntime,
  checkAttachedChatHost,
  checkChatHostFor,
  installBlocksChat,
  isAttachedLaunch,
  readChatOffered,
  startChatHostInstall,
  useChatHostInstall,
  useChatOffered,
} from "./chatHostInstall";
export { ChatHostInstallPanel } from "./ChatHostInstallPanel";
export { CHAT_NOTE_BUTTON_CLASS, ChatHostInstallAction } from "./ChatHostInstallAction";
export { ChatHostInstallNote } from "./ChatHostInstallNote";
export { ChatHostDownloadProgress } from "./ChatHostDownloadProgress";
export { LiveStatusText } from "./LiveStatusText";
export { useInstallFocus } from "./useInstallFocus";
export { usePageVisible } from "./usePageVisible";
export { closeChat } from "./closeChat";
export { reopenChat } from "./reopenChat";
export { isChatClosing, useChatClosing, useClosingChatRuns } from "./closingChats";
export { EndChatControl } from "./EndChatControl";
export { useEndChatFailed } from "./endChatFailures";
export { endedChatState, OutsideActivityMark, OUTSIDE_ACTIVITY_LABEL } from "./chatRunBadge";

export { useTaskChatHistory } from "./useTaskChatHistory";
