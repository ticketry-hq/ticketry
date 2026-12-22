import { reopenChat } from "../../agent-chat/reopenChat";
import { useRef, useState, type MutableRefObject } from "react";
import type {
  DesignDoc,
  ResumableTerminalSession,
  TabKind,
} from "../../agents/types";
import {
  useTerminalStore,
  useWorkspaceTabsStore,
  type ForegroundOwner,
  type SessionMeta,
} from "../../agents/terminal";
import { resumeTerminal } from "../../agents/api/agentApi";
import { FoundationGraphQlError } from "../../../shared/apollo/errorLink";
import {
  toast,
  useClientStore,
  useClientStore as useTicketWorkspaceStore,
} from "../../../state/clientStore";
import type { PendingTerminalTarget } from "./useRememberPendingTerminalTarget";
import { closeTerminalTab } from "./closeTerminalTab";
import { selectChatTab } from "../../workspace-state/selectChatTab";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";
import type { WorkspaceLauncherContext } from "../types";
import {
  openModuleChangesWorkspace,
  openTaskChangesWorkspace,
} from "../../agents/worktrees";

function resumeErrorMessage(error: unknown): string {
  const body = error instanceof FoundationGraphQlError ? error.extensions : null;
  const detail =
    body && typeof body === "object"
      ? (body as { detail?: unknown }).detail
      : null;
  const code =
    detail && typeof detail === "object" && "error" in detail
      ? String((detail as { error?: unknown }).error)
      : body && typeof body === "object" && "error" in body
        ? String((body as { error?: unknown }).error)
        : "";
  if (code === "cwd_missing") return "Working directory no longer exists";
  if (code === "run_still_active") {
    return "Session is still running - attach instead";
  }
  if (code === "resume_unsupported") return "This agent cannot resume sessions";
  return "Could not resume session";
}

export function useWorkspaceTabActions({
  bucket,
  projectId,
  moduleId,
  owner,
  scratch,
  activeKind,
  activeDocument,
  activeTerminalId,
  terminalIds,
  documents,
  sessions,
  isEditView,
  launchContext,
  engageTab,
  cancelRestoration,
  captureIntent,
  rememberPendingTerminalRef,
}: {
  bucket: string | null;
  projectId: string | null;
  moduleId: string | null;
  owner: ForegroundOwner;
  scratch: boolean;
  activeKind: TabKind;
  activeDocument: DesignDoc | null;
  activeTerminalId: string | null;
  terminalIds: readonly string[];
  documents: readonly DesignDoc[];
  sessions: Readonly<Record<string, SessionMeta>>;
  isEditView: boolean;
  launchContext: WorkspaceLauncherContext | null;
  engageTab: (tab: TaskWorkspaceTabIdentity) => void;
  cancelRestoration: () => void;
  captureIntent: () => (() => boolean);
  rememberPendingTerminalRef: MutableRefObject<PendingTerminalTarget | null>;
}) {
  const setActive = useTicketWorkspaceStore((state) => state.setActive);
  const setActiveDoc = useTicketWorkspaceStore((state) => state.setActiveDoc);
  const closeDoc = useTicketWorkspaceStore((state) => state.closeDoc);
  const reopenDoc = useTicketWorkspaceStore((state) => state.reopenDoc);
  const setEditViewZone = useClientStore((state) => state.setEditViewZone);
  const setNavigationModality = useClientStore(
    (state) => state.setNavigationModality,
  );
  const focusSession = useTerminalStore((state) => state.focusSession);
  const openSession = useTerminalStore((state) => state.openSession);
  const [resumingRunIds, setResumingRunIds] = useState<ReadonlySet<string>>(
    () => new Set(),
  );
  const resumingRunIdsRef = useRef(new Set<string>());

  function selectWorkspaceTab(tab: TaskWorkspaceTabIdentity): void {
    if (!bucket) return;
    cancelRestoration();
    rememberPendingTerminalRef.current = null;
    if (tab.kind === "details") {
      setActive(bucket, "details");
      if (owner === "studio") {
        rememberStudioWorkspaceTarget(bucket, { kind: "details" });
      }
    } else if (tab.kind === "changes") {
      if (owner === "studio" && moduleId) {
        if (scratch) openModuleChangesWorkspace(moduleId);
        else openTaskChangesWorkspace(moduleId, bucket);
        return;
      }
      setActive(bucket, "changes");
      if (owner === "studio") {
        rememberStudioWorkspaceTarget(bucket, { kind: "changes" });
      }
    } else if (tab.kind === "doc") {
      setActiveDoc(bucket, tab.id);
      const relPath = documents.find(
        (document) => document.id === tab.id,
      )?.rel_path;
      if (owner === "studio" && relPath) {
        rememberStudioWorkspaceTarget(bucket, { kind: "doc", relPath });
      }
    } else if (tab.kind === "chat") {
      const sessionId = useTerminalStore.getState().sessionByRun[tab.id] ?? null;
      selectChatTab({ bucket, owner, runId: tab.id, sessionId });
    } else {
      if (isEditView) useWorkspaceTabsStore.getState().tabSelected(bucket, tab.id);
      else focusSession(tab.id);
      setActive(bucket, "terminal");
      const agentRunId = sessions[tab.id]?.agentRunId;
      if (owner === "studio" && agentRunId) {
        rememberStudioWorkspaceTarget(bucket, { kind: "terminal", agentRunId });
      } else if (owner === "studio") {
        rememberPendingTerminalRef.current = { sessionId: tab.id, isCurrent: captureIntent() };
      }
    }
    if (!isEditView) engageTab(tab);
  }

  function diveWorkspaceTab(
    tab: TaskWorkspaceTabIdentity,
    activate: boolean,
  ): void {
    setEditViewZone("active-tab-body");
    if (activate) selectWorkspaceTab(tab);
  }

  function activateWorkspaceTerminal(id: string): void {
    const tab = { kind: "terminal", id } as const;
    if (isEditView) setEditViewZone("active-tab-body");
    selectWorkspaceTab(tab);
    if (isEditView) engageTab(tab);
  }

  function claimPointerZone(
    zone: "tab-strip" | "active-tab-body",
  ): void {
    setNavigationModality("pointer");
    setEditViewZone(zone);
  }

  function beginTaskAgentLaunch(): ((sessionId: string) => void) | void {
    if (!bucket) return;
    cancelRestoration();
    const isCurrent = captureIntent();
    return (sessionId) => {
      if (!isCurrent()) return;
      rememberLaunchedTaskAgent(sessionId, isCurrent);
    };
  }

  function closeWorkspaceDocument(docId: string): void {
    if (!bucket) return;
    const wasActive = activeKind === "doc" && activeDocument?.id === docId;
    if (wasActive) cancelRestoration();
    closeDoc(bucket, docId);
    if (owner === "studio" && wasActive) {
      rememberStudioWorkspaceTarget(bucket, { kind: "details" });
    }
  }

  function reopenWorkspaceDocument(docId: string): void {
    if (!bucket) return;
    cancelRestoration();
    reopenDoc(bucket, docId);
    const relPath = documents.find(
      (document) => document.id === docId,
    )?.rel_path;
    if (owner === "studio" && relPath) {
      rememberStudioWorkspaceTarget(bucket, { kind: "doc", relPath });
    }
  }

  function closeWorkspaceTerminal(sessionId: string): void {
    if (!bucket) return;
    const wasActive = (activeKind === "terminal" || activeKind === "chat") &&
      activeTerminalId === sessionId;
    if (wasActive) cancelRestoration();
    if (owner === "studio" && wasActive) {
      const index = terminalIds.indexOf(sessionId);
      const remaining = terminalIds.filter((id) => id !== sessionId);
      const nextSessionId = remaining[Math.min(index, remaining.length - 1)];
      const agentRunId = nextSessionId
        ? sessions[nextSessionId]?.agentRunId
        : null;
      rememberStudioWorkspaceTarget(
        bucket,
        agentRunId ? { kind: "terminal", agentRunId } : { kind: "details" },
      );
    }
    void closeTerminalTab(sessionId, bucket);
  }

  async function reopenWorkspaceChat(runId: string): Promise<boolean> {
    if (!bucket) return false;
    cancelRestoration();
    return reopenChat({ bucket, owner, runId, isCurrent: captureIntent() });
  }

  async function resumeWorkspaceTerminal(
    resumableSession: ResumableTerminalSession,
  ): Promise<void> {
    const sourceRunId = resumableSession.agent_run_id;
    if (!bucket || !projectId || resumingRunIdsRef.current.has(sourceRunId)) {
      return;
    }
    cancelRestoration();
    const isCurrent = captureIntent();
    resumingRunIdsRef.current.add(sourceRunId);
    setResumingRunIds(new Set(resumingRunIdsRef.current));
    try {
      const resumed = await resumeTerminal({
        source: resumableSession,
        projectId,
        moduleId: moduleId ?? "",
        taskId: scratch ? null : bucket,
      });
      const restoredSessionId = useTerminalStore.getState()
        .sessionByRun[resumed.agent_run_id];
      const successorSessionId = restoredSessionId ??
        openSession({
          taskId: scratch ? null : bucket,
          projectId,
          moduleId: moduleId ?? undefined,
          agent: resumableSession.agent,
          agentRunId: resumed.agent_run_id,
          isPlanning: resumableSession.scope === "plan",
          isInstant: resumableSession.scope === "instant",
          select: false,
        });
      if (!isCurrent()) return;
      focusSession(successorSessionId);
      setActive(bucket, "terminal");
      if (owner === "studio") {
        rememberStudioWorkspaceTarget(bucket, {
          kind: "terminal",
          agentRunId: resumed.agent_run_id,
        });
      }
    } catch (error) {
      toast.error(resumeErrorMessage(error));
    } finally {
      resumingRunIdsRef.current.delete(sourceRunId);
      setResumingRunIds(new Set(resumingRunIdsRef.current));
    }
  }

  /**
   * A task run launched from `＋ Agent` must survive leaving and re-entering
   * the ticket (CODING-1436). The agent picker opens the session and activates
   * the terminal surface itself; the run has no durable id yet, so the only
   * thing left for the workspace is to arm the pending-terminal handoff that
   * persists `{ kind: "terminal", agentRunId }` once the id arrives.
   */
  function rememberLaunchedTaskAgent(sessionId: string, isCurrent = captureIntent()): void {
    if (!bucket || !launchContext || launchContext.kind !== "task") return;
    if (owner === "studio" && isCurrent()) {
      rememberPendingTerminalRef.current = { sessionId, isCurrent };
    }
  }

  return {
    selectWorkspaceTab,
    activateWorkspaceTerminal,
    diveWorkspaceTab,
    claimPointerZone,
    closeWorkspaceDocument,
    reopenWorkspaceDocument,
    reopenWorkspaceChat,
    closeWorkspaceTerminal,
    resumeWorkspaceTerminal,
    beginTaskAgentLaunch,
    rememberLaunchedTaskAgent,
    resumingRunIds,
  };
}
