import type { ReactNode } from "react";
import { LifecycleBadge, type SessionTab } from "../agents/terminal";
import { ChatTabGlyph } from "./ChatStateIcon";

/** What the workspace strip needs to draw one chat tab. */
export interface ChatWorkspaceTabPresentation {
  readonly label: string;
  readonly accessibleName: string;
  readonly title: string;
  readonly closeLabel: string;
  readonly icon: ReactNode;
  readonly badge: ReactNode;
}

export function chatWorkspaceTabPresentation(
  tab: SessionTab,
  terminalLabel: string,
): ChatWorkspaceTabPresentation {
  const accessibleName = `Chat for ${terminalLabel}`;
  return {
    label: "Chat",
    accessibleName,
    title: accessibleName,
    closeLabel: `Close chat for ${terminalLabel}`,
    icon: <ChatTabGlyph />,
    // The run's lifecycle is the same fact on both tabs, so the chat tab uses
    // the terminal tab's badge.
    badge: <LifecycleBadge state={tab.lifecycle} agent={tab.meta.agent} />,
  };
}

/**
 * The chat tab beside a run's terminal tab. The strip supplies its own tab
 * chrome through `renderTab`, so selection, highlight and drop seams match
 * every other workspace tab.
 */
export function ChatWorkspaceTab({
  tab,
  terminalLabel,
  renderTab,
}: {
  tab: SessionTab;
  terminalLabel: string;
  renderTab: (presentation: ChatWorkspaceTabPresentation) => ReactNode;
}) {
  return <>{renderTab(chatWorkspaceTabPresentation(tab, terminalLabel))}</>;
}
