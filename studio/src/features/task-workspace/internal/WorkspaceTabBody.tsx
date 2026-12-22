import {
  lazy,
  Suspense,
  useCallback,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { ChatTabBody, NO_CHAT_TABS, type ChatTabs } from "../../agent-chat";
import type {
  DesignDoc,
  TabKind,
} from "../../agents/types";
import type { ForegroundOwner } from "../../agents/terminal";
import {
  useClientStore,
  type EditViewZone,
} from "../../../state/clientStore";
import { selectChatTab } from "../../workspace-state/selectChatTab";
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
  hidden = false,
  details,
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
  hidden?: boolean;
  details: ReactNode;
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
  const preserveChatOutsideActivity = useClientStore(
    (state) => state.workspaces[bucket]?.preserveChatOutsideActivity === true,
  );
  const terminalEngaged = bodyEngaged && activeKind === "terminal";
  const terminalRingBox =
    activeKind === "terminal" ? "top-0 bottom-0 -left-2 -right-2" : "inset-0";

  return (
    <div
      ref={bodyRef}
      hidden={hidden}
      data-navigation-zone={isEditView ? "active-tab-body" : undefined}
      tabIndex={isEditView ? -1 : undefined}
      onMouseDown={(event) => {
        if (isEditView) onClaimPointerZone("active-tab-body");
        if (workspaceActive && event.target instanceof HTMLElement) {
          if (activeTab.kind === "chat" && preserveChatOutsideActivity) {
            selectChatTab({ bucket, owner, runId: activeTab.id, sessionId: null });
          }
          onEngageTab(activeTab);
        }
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
              ? "absolute inset-0"
              : "hidden"
          }
        >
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
        <ChatTabBody
          key={activeTab.id}
          runId={activeTab.id}
          selected={workspaceActive}
          hosted={chatTabs.get(activeTab.id)?.hosted ?? false}
          preview={chatPreview && editViewZone !== "active-tab-body"}
          outsideActivityAt={chatTabs.get(activeTab.id)?.outsideActivityAt ?? null}
          preserveOutsideActivity={preserveChatOutsideActivity}
        />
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
