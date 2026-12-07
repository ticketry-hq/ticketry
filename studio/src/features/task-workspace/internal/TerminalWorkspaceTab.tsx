import {
  isLiveTerminalState,
  LifecycleBadge,
  providerToneClasses,
  type SessionTab,
  type TerminalRunPresentation,
} from "../../agents/terminal";
import type { WorkspaceTabReorderDrag } from "../../workspace-tabs/internal/useWorkspaceTabReorderDrag";
import { WorkspaceTab } from "./WorkspaceTab";
import { terminalTabDropMarker } from "./chatTabDropMarker";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";

/** Visible label and assistive names of one run's terminal tab. */
export function terminalTabNames(
  tab: SessionTab,
  presentation: TerminalRunPresentation,
  conversationTitle: string | null,
): { label: string; accessibleName: string; closeLabel: string } {
  const acceptedConversationTitle = tab.meta.isInstant ? conversationTitle : null;
  if (!acceptedConversationTitle) {
    return {
      label: presentation.label,
      accessibleName: presentation.accessibleName,
      closeLabel: presentation.closeName,
    };
  }
  const accessibleName =
    `${acceptedConversationTitle} ${tab.meta.agent ?? "agent"} terminal`;
  return {
    label: acceptedConversationTitle,
    accessibleName,
    closeLabel: `Close ${accessibleName}`,
  };
}

/** One run's terminal tab in the workspace strip. */
export function TerminalWorkspaceTab({
  identity,
  tab,
  presentation,
  conversationTitle,
  active,
  highlighted,
  allowHoverEmphasis,
  reorderDrag,
  hasChatTab,
  registerRef,
  onActivate,
  onClose,
}: {
  identity: TaskWorkspaceTabIdentity;
  tab: SessionTab;
  presentation: TerminalRunPresentation;
  conversationTitle: string | null;
  active: boolean;
  highlighted: boolean;
  allowHoverEmphasis: boolean;
  reorderDrag: WorkspaceTabReorderDrag;
  /** The run's chat tab follows this tab and draws its far drop marker. */
  hasChatTab: boolean;
  registerRef: (node: HTMLDivElement | null) => void;
  onActivate: (sessionId: string) => void;
  onClose: (sessionId: string) => void;
}) {
  const names = terminalTabNames(tab, presentation, conversationTitle);
  return (
    <WorkspaceTab
      label={names.label}
      accessibleName={names.accessibleName}
      title={presentation.hoverTitle || undefined}
      active={active}
      highlighted={highlighted}
      allowHoverEmphasis={allowHoverEmphasis}
      tone={providerToneClasses({
        agent: tab.meta.agent,
        live: isLiveTerminalState(tab.lifecycle),
        selected: active,
      })}
      /* Attention axis — its own palette, independent of provider tone. */
      badge={<LifecycleBadge state={tab.lifecycle} agent={tab.meta.agent} />}
      onClick={(event) => {
        if (!reorderDrag.consumePostDropClick(event)) onActivate(tab.id);
      }}
      onClose={(event) => {
        if (!reorderDrag.consumePostDropClick(event)) onClose(tab.id);
      }}
      closeLabel={names.closeLabel}
      dropIntent={terminalTabDropMarker(reorderDrag.dropIntentFor(identity), hasChatTab)}
      registerRef={registerRef}
      dragSourceProps={reorderDrag.dragSourcePropsFor(identity)}
      dropTargetProps={reorderDrag.dropTargetPropsFor(identity)}
    />
  );
}
