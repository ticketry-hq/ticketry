import type { ReactNode } from "react";
import { ChatTabGlyph } from "./ChatStateIcon";
import { ChatRunBadge } from "./chatRunBadge";
import type { ChatTab } from "./chatTabModel";
import { useChatClosing } from "./closingChats";

/** What the workspace strip needs to draw one chat tab. */
export interface ChatWorkspaceTabPresentation {
  readonly label: string;
  readonly accessibleName: string;
  readonly title: string;
  readonly closeLabel: string;
  readonly icon: ReactNode;
  readonly badge: ReactNode;
  /** A hosted chat's close has been sent and not yet answered. */
  readonly closing: boolean;
}

/**
 * A development chat is named after the terminal it sits beside; a hosted
 * chat is its own Conversation and is named after its title, and a ticket's
 * Chat tab after its ticket.
 */
export function chatWorkspaceTabPresentation(
  chat: ChatTab,
  terminalLabel: string | null,
  closing = false,
): ChatWorkspaceTabPresentation {
  const subject = chat.hosted ? chat.label : terminalLabel ?? chat.label;
  const name = chat.ticketChatName ?? "Chat";
  const owner = chat.location
    ? [chat.location.person_name, chat.location.mac_name].filter(Boolean).join(" on ")
    : null;
  const accessibleName = [`${name} for ${subject}`, owner, chat.location?.last_known ? "Last known" : null]
    .filter(Boolean).join(" · ");
  return {
    label: owner ? `${name} · ${owner}` : name,
    accessibleName,
    title: chat.ended ? `${accessibleName} (ended)` : accessibleName,
    closeLabel: `Close ${name.toLowerCase()} for ${subject}`,
    icon: <ChatTabGlyph />,
    badge: <ChatRunBadge chat={chat} />,
    closing,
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
  const closing = useChatClosing(chat.runId);
  return <>{renderTab(chatWorkspaceTabPresentation(chat, terminalLabel, closing))}</>;
}
