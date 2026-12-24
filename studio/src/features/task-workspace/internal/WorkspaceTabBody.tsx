import { useMoveFeedback } from "../../board-sharing/chatMoveFeedback";
import { ChatMoveControls } from "../../board-sharing/ChatMoveControls";
import { studioRuntime } from "../../../runtime";
import {
  lazy,
  Suspense,
  useCallback,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { ChatTabBody, EndChatControl, NO_CHAT_TABS, type ChatTabs } from "../../agent-chat";
import type {
  DesignDoc,
  TabKind,
} from "../../agents/types";
import type { ForegroundOwner } from "../../agents/terminal";
import {
  useClientStore,
  type EditViewZone,
} from "../../../state/clientStore";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";
import { isTerminalInputElement } from "../../agents/terminal";
import { DetailsSurfaceActiveContext } from "./detailsSurfaceContext";
import { WorkspaceChangesSurface } from "./WorkspaceChangesSurface";
import { WorkspaceTerminalHost } from "./WorkspaceTerminalHost";

const WorkspaceDocument = lazy(async () => ({
  default: (await import("../documents/WorkspaceDocument")).WorkspaceDocument,
}));

export function WorkspaceTabBody({
  bodyRef,
  detailsSurfaceRef,
  bucket,
  moduleId = null,
  owner,
  workspaceActive = true,
  details,
  startBox = null,
  activeKind,
  activeDocument,
  openDocuments,
  terminalIds,
  activeTerminalId,
  requestedSurface,
  surfaceFocusSignal,
  canFocusSurface,
  requestedTerminalId,
  terminalFocusSignal,
  canFocusTerminal,
  activeTab,
  chatTabs = NO_CHAT_TABS,
  isEditView,
  editViewZone,
  showZoneChrome,
  bodyEngaged,
  onClaimPointerZone,
  onEngageTab,
  onSetEditViewZone,
}: {
  bodyRef: RefObject<HTMLDivElement>;
  detailsSurfaceRef: RefObject<HTMLDivElement>;
  bucket: string;
  moduleId?: string | null;
  owner: ForegroundOwner;
  /** False while another main workspace is presented over this retained host. */
  workspaceActive?: boolean;
  details: ReactNode;
  /** Pinned over the active document. */
  startBox?: ReactNode;
  activeKind: TabKind;
  activeDocument: DesignDoc | null;
  openDocuments: readonly DesignDoc[];
  terminalIds: readonly string[];
  activeTerminalId: string | null;
  requestedSurface: TaskWorkspaceTabIdentity | null;
  surfaceFocusSignal: number;
  canFocusSurface: ((target?: HTMLElement | null) => boolean) | null;
  requestedTerminalId: string | null;
  terminalFocusSignal: number;
  canFocusTerminal: ((target?: HTMLElement | null) => boolean) | null;
  activeTab: TaskWorkspaceTabIdentity;
  /** The chat tabs shown, keyed by run. */
  chatTabs?: ChatTabs;
  isEditView: boolean;
  editViewZone: EditViewZone;
  showZoneChrome: boolean;
  bodyEngaged: boolean;
  onClaimPointerZone: (zone: "active-tab-body") => void;
  onEngageTab: (tab: TaskWorkspaceTabIdentity) => void;
  onSetEditViewZone: (zone: "active-tab-body") => void;
}) {
  const chatMove = studioRuntime().chatMove;
  const [pendingNativeHides, setPendingNativeHides] = useState<ReadonlySet<string>>(
    () => new Set(),
  );
  const handleNativeVisibilityPendingChange = useCallback(
    (runId: string, pending: boolean) => {
      setPendingNativeHides((current) => {
        const next = new Set(current);
        if (pending) next.add(runId);
        else next.delete(runId);
        return next.size === current.size && [...next].every((id) => current.has(id))
          ? current
          : next;
      });
    },
    [],
  );
  // A keyboard preview ends when the chat is engaged: Right selects it afresh,
  // Enter (dive) moves the zone into the body.
  const chatPreview = useClientStore(
    (state) => state.workspaces[bucket]?.chatPreview === true,
  );
  const terminalEngaged = bodyEngaged && activeKind === "terminal";
  const terminalRingBox =
    activeKind === "terminal" ? "top-0 bottom-0 -left-2 -right-2" : "inset-0";

  const taskChatFocusRef = useRef<HTMLDivElement>(null);
  const activeChat = activeTab.kind === "chat" ? chatTabs.get(activeTab.id) : undefined;
  const moveFeedback = useMoveFeedback(activeChat?.runId);
  const showMove = chatMove && moduleId && (!activeChat?.ended || moveFeedback);
  const showEnd = activeChat && !activeChat.ended && !activeChat.location?.remote;
  const taskChatTitle = activeChat?.ticketChatName
    ? `${activeChat.ticketChatName} for ${activeChat.label}`
    : null;
  return (
    <div
      ref={bodyRef}
      data-navigation-zone={isEditView ? "active-tab-body" : undefined}
      tabIndex={isEditView ? -1 : undefined}
      onMouseDown={(event) => {
        if (isEditView) onClaimPointerZone("active-tab-body");
        if (workspaceActive && event.target instanceof HTMLElement) onEngageTab(activeTab);
      }}
      onFocus={
        isEditView ? () => onSetEditViewZone("active-tab-body") : undefined
      }
      onFocusCapture={
        isEditView
          ? (event) => {
              if (
                !useClientStore.getState().editViewBodyEngaged &&
                isTerminalInputElement(event.target)
              ) {
                bodyRef.current?.focus({ preventScroll: true });
              }
            }
          : undefined
      }
      className={`relative min-h-0 flex-1 outline-none transition-opacity duration-150 motion-reduce:transition-none ${
        showZoneChrome && editViewZone !== "active-tab-body"
          ? "opacity-[0.65]"
          : ""
      }`}
    >
      <div
        ref={detailsSurfaceRef}
        tabIndex={-1}
        data-testid="workspace-details-surface"
        className={
          activeKind === "details"
            ? "absolute inset-0 overflow-auto"
            : "hidden"
        }
      >
        <DetailsSurfaceActiveContext.Provider value={activeKind === "details"}>
          {details}
        </DetailsSurfaceActiveContext.Provider>
      </div>
      <WorkspaceChangesSurface
        bucket={bucket}
        moduleId={moduleId}
        active={activeKind === "changes"}
      />
      {/* One iframe per open document, kept mounted so switching docs
          or tabs never reloads them; visibility toggles per active doc. */}
      {openDocuments.map((document) => (
        <div
          key={document.id}
          className={
            activeKind === "doc" && activeDocument?.id === document.id
              ? "absolute inset-0 flex flex-col"
              : "hidden"
          }
        >
          {activeKind === "doc" && activeDocument?.id === document.id ? startBox : null}
          <div className="relative min-h-0 flex-1">
          <Suspense fallback={null}>
            <WorkspaceDocument
              doc={document}
              canFocus={canFocusSurface ?? undefined}
              focusSignal={
                requestedSurface?.kind === "doc" &&
                requestedSurface.id === document.id
                  ? surfaceFocusSignal
                  : 0
              }
            />
          </Suspense>
          </div>
        </div>
      ))}
      <WorkspaceTerminalHost
        bucket={bucket}
        owner={owner}
        shown={activeKind === "terminal"}
        active={workspaceActive && terminalIds.length > 0 && activeKind === "terminal"}
        engaged={terminalEngaged}
        showZoneChrome={showZoneChrome}
        ringBox={terminalRingBox}
        canFocusTerminal={canFocusTerminal}
        focusSignal={requestedTerminalId === activeTerminalId ? terminalFocusSignal : 0}
        onNativeVisibilityPendingChange={handleNativeVisibilityPendingChange}
      />
      {activeTab.kind === "chat" ? (
        <div
          key={activeTab.id}
          ref={taskChatFocusRef}
          tabIndex={taskChatTitle ? -1 : undefined}
          role={taskChatTitle ? "region" : undefined}
          aria-label={taskChatTitle ?? undefined}
          className="absolute inset-0 flex min-h-0 flex-col focus-visible:outline focus-visible:outline-focus-accent"
        >
          {taskChatTitle && activeChat && (showMove || showEnd) ? (
            <div className="flex shrink-0 items-start justify-end gap-2 border-b border-pane-border px-2 py-1">
              {showMove && chatMove && moduleId && (
                <ChatMoveControls key={activeChat.runId} runId={activeChat.runId} moduleId={moduleId} runtime={chatMove} ended={activeChat.ended} />
              )}
              {showEnd && (
                <EndChatControl
                  runId={activeChat.runId}
                  title={taskChatTitle}
                  returnFocusRef={taskChatFocusRef}
                />
              )}
            </div>
          ) : null}
          <div className="relative min-h-0 flex-1">
            {activeChat?.location?.remote && !studioRuntime().agentChat?.remoteViews ? (
              <div className="p-4 text-sm text-text-muted">
                <p>{activeChat.location.person_name
                  ? `${activeChat.location.person_name} on ${activeChat.location.mac_name}`
                  : activeChat.location.mac_name}</p>
                {activeChat.location.last_known ? <p>Last known status</p> : null}
              </div>
            ) : (
              <ChatTabBody
                runId={activeTab.id}
                selected={workspaceActive}
                hosted={activeChat?.hosted ?? false}
                remoteMacName={activeChat?.location?.remote ? activeChat.location.mac_name : undefined}
                preview={chatPreview && editViewZone !== "active-tab-body"}
                outsideActivityAt={activeChat?.outsideActivityAt ?? null}
              />
            )}
          </div>
        </div>
      ) : null}
      {pendingNativeHides.size > 0 ? (
        <div
          aria-hidden="true"
          data-testid="native-viewer-transition-shield"
          className="absolute inset-0 z-[60] bg-pane-panel"
          data-native-terminal-overlay
        />
      ) : null}
      {showZoneChrome && editViewZone === "active-tab-body" && !bodyEngaged && (
        <div
          aria-hidden="true"
          data-navigation-highlight="active-tab-body"
          className={`pointer-events-none absolute ${terminalRingBox} z-50 ring-1 ring-focus-accent ring-inset`}
        />
      )}
    </div>
  );
}
