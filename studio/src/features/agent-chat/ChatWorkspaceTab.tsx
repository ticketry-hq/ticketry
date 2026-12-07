import type { ReactNode } from "react";
import { ChatTabGlyph } from "./ChatStateIcon";
import { ChatRunBadge } from "./chatRunBadge";
import type { ChatTab } from "./chatTabModel";

/** What the workspace strip needs to draw one chat tab. */
export interface ChatWorkspaceTabPresentation {
  readonly label: string;
  readonly accessibleName: string;
  readonly title: string;
  readonly closeLabel: string;
  readonly icon: ReactNode;
  readonly badge: ReactNode;
}

/**
 * A development chat is named after the terminal it sits beside; a hosted
 * chat is its own Conversation and is named after its title.
 */
export function chatWorkspaceTabPresentation(
  chat: ChatTab,
  terminalLabel: string | null,
): ChatWorkspaceTabPresentation {
  const subject = chat.hosted ? chat.label : terminalLabel ?? chat.label;
  const accessibleName = `Chat for ${subject}`;
  return {
    label: "Chat",
    accessibleName,
    title: chat.ended ? `${accessibleName} (ended)` : accessibleName,
    closeLabel: `Close chat for ${subject}`,
    icon: <ChatTabGlyph />,
    badge: <ChatRunBadge chat={chat} />,
  };
}

/**
 * One chat tab. The strip supplies its own tab chrome through `renderTab`, so
 * selection, highlight and drop seams match every other workspace tab.
 */
export function ChatWorkspaceTab({
  chat,
  terminalLabel,
  renderTab,
}: {
  chat: ChatTab;
  terminalLabel: string | null;
  renderTab: (presentation: ChatWorkspaceTabPresentation) => ReactNode;
}) {
  return <>{renderTab(chatWorkspaceTabPresentation(chat, terminalLabel))}</>;
}
