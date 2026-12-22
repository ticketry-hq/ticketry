import { useCallback, useEffect, useRef, type ReactNode, type RefObject } from "react";
import type { DesignDoc, TabKind } from "../../agents/types";
import {
  isLiveTerminalState,
  presentTerminalRuns,
  type SessionTab,
} from "../../agents/terminal";
import { ChatWorkspaceTab, closeChat, type ChatTabs } from "../../agent-chat";
import type { EditViewZone } from "../../../state/clientStore";
import { WorkspaceTab } from "./WorkspaceTab";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";
import type { WorkspaceTabReorderDrag } from "../../workspace-tabs/internal/useWorkspaceTabReorderDrag";
import { workspaceTabIdentityKey } from "../../workspace-tabs/ordering";
import { WorkspaceLauncher } from "./WorkspaceLauncher";
import { TerminalWorkspaceTab, terminalTabNames } from "./TerminalWorkspaceTab";
import { INERT_DRAG_SOURCE, INERT_DROP_TARGET } from "./inertTabDrag";
import { chatTabDropMarker } from "./chatTabDropMarker";
import type { WorkspaceLauncherContext } from "../types";

// A run stops being live when it ends; from then on colour is neutral grey
// rather than a faded provider hue, which no one can identify anyway. The rule
// itself is shared with the dormant chips so the two rows cannot disagree.
function isLiveTerminal(tab: SessionTab): boolean {
  return isLiveTerminalState(tab.lifecycle);
}

function isHighlighted(
  highlightedTab: TaskWorkspaceTabIdentity,
  identity: TaskWorkspaceTabIdentity,
): boolean {
  return workspaceTabIdentityKey(highlightedTab) === workspaceTabIdentityKey(identity);
}

export function WorkspaceTabStrip({
  tabStripRef,
  launcherTriggerRef,
  isEditView,
  editViewZone,
  showZoneChrome,
  allowTabHoverEmphasis,
  showTabHighlight,
  highlightedTab,
  activeKind,
  activeDoc,
  activeTerminalId,
  documents,
  terminalTabs,
  chatTabs,
  orderedTabs,
  activeTab,
  reorderDrag,
  bucket,
  launchContext,
  conversationTitle,
  onClaimPointerZone,
  onSetEditViewZone,
  onSelectTab,
  onActivateTerminal,
  onCloseDocument,
  onCloseTerminal,
  onTaskAgentLaunched,
  onTaskAgentLaunchStarted,
  trailing,
  dormantOnly = false,
}: {
  tabStripRef: RefObject<HTMLDivElement>;
  launcherTriggerRef: RefObject<HTMLButtonElement>;
  isEditView: boolean;
  editViewZone: EditViewZone;
  showZoneChrome: boolean;
  allowTabHoverEmphasis: boolean;
  showTabHighlight: boolean;
  highlightedTab: TaskWorkspaceTabIdentity;
  activeKind: TabKind;
  activeDoc: DesignDoc | null;
  activeTerminalId: string | null;
  documents: readonly DesignDoc[];
  terminalTabs: readonly SessionTab[];
  /** The chat tabs `orderedTabs` names, keyed by run. */
  chatTabs: ChatTabs;
  orderedTabs: readonly TaskWorkspaceTabIdentity[];
  activeTab: TaskWorkspaceTabIdentity;
  reorderDrag: WorkspaceTabReorderDrag;
  bucket: string;
  launchContext: WorkspaceLauncherContext | null;
  conversationTitle: string | null;
  onClaimPointerZone: (zone: "tab-strip") => void;
  onSetEditViewZone: (zone: "tab-strip") => void;
  onSelectTab: (tab: TaskWorkspaceTabIdentity) => void;
  onActivateTerminal: (sessionId: string) => void;
  onCloseDocument: (docId: string) => void;
  onCloseTerminal: (sessionId: string) => void;
  onTaskAgentLaunched: (sessionId: string) => void;
  onTaskAgentLaunchStarted: () => ((sessionId: string) => void) | void;
  /** Pinned to the strip's right end, outside the scrolling tabs. */
  trailing?: ReactNode;
  dormantOnly?: boolean;
}) {
  const tabRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const registerTabRef = useCallback(
    (identity: TaskWorkspaceTabIdentity, node: HTMLDivElement | null) => {
      tabRefs.current[workspaceTabIdentityKey(identity)] = node;
    },
    [],
  );
  const orderKey = orderedTabs.map(workspaceTabIdentityKey).join("\0");
  const activeKey = workspaceTabIdentityKey(activeTab);

  useEffect(() => {
    tabRefs.current[activeKey]?.scrollIntoView?.({
      block: "nearest",
      inline: "nearest",
    });
  }, [activeKey, orderKey]);

  const documentById = new Map(documents.map((document) => [document.id, document]));
  const terminalPresentations = presentTerminalRuns(
    terminalTabs.map((tab) => ({
      key: tab.id,
      agent: tab.meta.agent,
      launchState: tab.launchState,
      launchModel: tab.launchModel,
      isPlanning: tab.meta.isPlanning,
      isInstant: tab.meta.isInstant,
      live: isLiveTerminal(tab),
    })),
  );
  const terminalById = new Map(
    terminalTabs.map((tab, index) => [
      tab.id,
      { tab, presentation: terminalPresentations[index] },
    ]),
  );
  const chatRunIds = new Set(
    orderedTabs.flatMap((identity) => (identity.kind === "chat" ? [identity.id] : [])),
  );
  const terminalByRun = new Map(
    [...terminalById.values()].flatMap((terminal) =>
      terminal.tab.meta.agentRunId ? [[terminal.tab.meta.agentRunId, terminal] as const] : [],
    ),
  );

  return (
    <div
      ref={tabStripRef}
      role={dormantOnly ? undefined : "tablist"}
      aria-label={dormantOnly ? undefined : "Workspace tabs"}
      data-testid="workspace-tabs"
      data-navigation-zone={isEditView ? "tab-strip" : undefined}
      tabIndex={isEditView ? -1 : undefined}
      onMouseDown={isEditView ? () => onClaimPointerZone("tab-strip") : undefined}
      onFocus={isEditView ? () => onSetEditViewZone("tab-strip") : undefined}
      className={`mb-1 flex min-w-0 shrink-0 flex-nowrap gap-1 border-b border-pane-border pb-1 outline-none transition-opacity duration-150 motion-reduce:transition-none ${dormantOnly ? "justify-end" : ""} ${
        isEditView
          ? `min-h-10 items-center px-1 py-1 ${
              showZoneChrome
                ? editViewZone === "tab-strip"
                  ? "ring-1 ring-focus-accent ring-inset"
                  : "opacity-[0.65]"
                : ""
            }`
          : ""
      }`}
    >
      <div
        role="presentation"
        data-testid="workspace-tab-scroll"
        className={dormantOnly
          ? "hidden"
          : "flex min-w-0 flex-1 flex-nowrap gap-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"}
      >
        {orderedTabs.map((identity) => {
        if (identity.kind === "details") {
          return (
            <WorkspaceTab
              key="details"
              label="Details"
              active={activeKind === "details"}
              highlighted={showTabHighlight && highlightedTab.kind === "details"}
              allowHoverEmphasis={allowTabHoverEmphasis}
              onClick={(event) => {
                if (!reorderDrag.consumePostDropClick(event)) {
                  onSelectTab({ kind: "details" });
                }
              }}
              dropIntent={reorderDrag.dropIntentFor(identity)}
              registerRef={(node) => registerTabRef(identity, node)}
              dragSourceProps={reorderDrag.dragSourcePropsFor(identity)}
              dropTargetProps={reorderDrag.dropTargetPropsFor(identity)}
            />
          );
        }
        if (identity.kind === "changes") {
          return (
            <WorkspaceTab
              key="changes"
              label="Changes"
              active={activeKind === "changes"}
              highlighted={showTabHighlight && highlightedTab.kind === "changes"}
              allowHoverEmphasis={allowTabHoverEmphasis}
              onClick={(event) => {
                if (!reorderDrag.consumePostDropClick(event)) {
                  onSelectTab({ kind: "changes" });
                }
              }}
              dropIntent={reorderDrag.dropIntentFor(identity)}
              registerRef={(node) => registerTabRef(identity, node)}
              dragSourceProps={reorderDrag.dragSourcePropsFor(identity)}
              dropTargetProps={reorderDrag.dropTargetPropsFor(identity)}
            />
          );
        }
        if (identity.kind === "doc") {
          const document = documentById.get(identity.id);
          if (!document) return null;
          return (
            <WorkspaceTab
              key={`doc:${document.id}`}
              label={document.label}
              active={activeKind === "doc" && activeDoc?.id === document.id}
              highlighted={
                showTabHighlight &&
                highlightedTab.kind === "doc" &&
                highlightedTab.id === document.id
              }
              allowHoverEmphasis={allowTabHoverEmphasis}
              onClick={(event) => {
                if (!reorderDrag.consumePostDropClick(event)) {
                  onSelectTab({ kind: "doc", id: document.id });
                }
              }}
              onClose={(event) => {
                if (!reorderDrag.consumePostDropClick(event)) {
                  onCloseDocument(document.id);
                }
              }}
              dropIntent={reorderDrag.dropIntentFor(identity)}
              registerRef={(node) => registerTabRef(identity, node)}
              dragSourceProps={reorderDrag.dragSourcePropsFor(identity)}
              dropTargetProps={reorderDrag.dropTargetPropsFor(identity)}
            />
          );
        }
        if (identity.kind === "chat") {
          const chat = chatTabs.get(identity.id);
          if (!chat) return null;
          const terminal = terminalByRun.get(identity.id) ?? null;
          const active = activeKind === "chat" && activeTab.kind === "chat" &&
            activeTab.id === identity.id;
          // A hosted chat (a ticket's Chat tab) stands alone and moves like a
          // terminal tab. A development chat follows its terminal tab and only
          // shows that terminal's far drop marker.
          const movable = chat.hosted;
          return (
            <ChatWorkspaceTab
              key={`chat:${identity.id}`}
              chat={chat}
              terminalLabel={terminal
                ? terminalTabNames(terminal.tab, terminal.presentation, conversationTitle).label
                : null}
              renderTab={(presented) => (
                <WorkspaceTab
                  label={presented.label}
                  accessibleName={presented.accessibleName}
                  title={presented.title}
                  icon={presented.icon}
                  badge={presented.badge}
                  active={active}
                  highlighted={showTabHighlight && isHighlighted(highlightedTab, identity)}
                  allowHoverEmphasis={allowTabHoverEmphasis}
                  onClick={(event) => {
                    if (!reorderDrag.consumePostDropClick(event)) onSelectTab(identity);
                  }}
                  // A development chat hides; a hosted chat closes (ending it when live).
                  onClose={(event) => {
                    if (!reorderDrag.consumePostDropClick(event)) void closeChat(bucket, identity.id);
                  }}
                  closeLabel={presented.closeLabel}
                  closing={presented.closing}
                  dropIntent={movable
                    ? reorderDrag.dropIntentFor(identity)
                    : terminal
                      ? chatTabDropMarker(
                        reorderDrag.dropIntentFor({ kind: "terminal", id: terminal.tab.id }),
                      )
                      : null}
                  registerRef={(node) => registerTabRef(identity, node)}
                  // A chat whose close is in flight neither moves nor takes a drop.
                  dragSourceProps={movable && !presented.closing
                    ? reorderDrag.dragSourcePropsFor(identity)
                    : INERT_DRAG_SOURCE}
                  dropTargetProps={movable && !presented.closing
                    ? reorderDrag.dropTargetPropsFor(identity)
                    : INERT_DROP_TARGET}
                />
              )}
            />
          );
        }
        const terminal = terminalById.get(identity.id);
        if (!terminal) return null;
        return (
          <TerminalWorkspaceTab
            key={terminal.tab.id}
            identity={identity}
            tab={terminal.tab}
            presentation={terminal.presentation}
            conversationTitle={conversationTitle}
            active={activeKind === "terminal" && activeTerminalId === terminal.tab.id}
            highlighted={showTabHighlight && isHighlighted(highlightedTab, identity)}
            allowHoverEmphasis={allowTabHoverEmphasis}
            reorderDrag={reorderDrag}
            hasChatTab={chatRunIds.has(terminal.tab.meta.agentRunId ?? "")}
            registerRef={(node) => registerTabRef(identity, node)}
            onActivate={onActivateTerminal}
            onClose={onCloseTerminal}
          />
        );
        })}
        {launchContext && (
          <WorkspaceLauncher
            bucket={bucket}
            launchContext={launchContext}
            triggerRef={launcherTriggerRef}
            onTaskAgentLaunched={onTaskAgentLaunched}
            onTaskAgentLaunchStarted={onTaskAgentLaunchStarted}
          />
        )}
      </div>
      {trailing}
    </div>
  );
}
