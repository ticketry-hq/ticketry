import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  type MutableRefObject,
} from "react";
import {
  bucketOfMeta,
  instantRunTicketFor,
  isScratchBucket,
  useTerminalStore,
  useWorkspaceTabsStore,
  type ForegroundOwner,
} from "../../agents/terminal";
import { CHAT_RUN_HOST } from "../../agents/status";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";
import type { PendingTerminalTarget } from "./useRememberPendingTerminalTarget";
import type { DesignDoc } from "../../agents/types";
import type { TabKind } from "../../agents/types";
import { useClientStore } from "../../workspace-state";
import {
  readStudioWorkspaceTarget,
  rememberStudioWorkspaceTarget,
  type StudioWorkspaceTarget,
} from "../../workspace-state/studioWorkspaceTarget";

function sameTarget(left: StudioWorkspaceTarget | null, right: StudioWorkspaceTarget): boolean {
  if (left?.kind !== right.kind) return false;
  if (left.kind === "doc" && right.kind === "doc") return left.relPath === right.relPath;
  if (left.kind === "terminal" && right.kind === "terminal") return left.agentRunId === right.agentRunId;
  if (left.kind === "chat" && right.kind === "chat") {
    return left.agentRunId === right.agentRunId &&
      left.preserveOutsideActivity === right.preserveOutsideActivity;
  }
  return true;
}

/**
 * A run listed in this page's Conversations as a hosted chat (no terminal).
 * Hosted chats show only in a module's Conversations (scratch) workspace.
 */
export function isListedHostedChat(bucket: string, runId: string): boolean {
  return isScratchBucket(bucket) && instantRunTicketFor(runId)?.host === CHAT_RUN_HOST;
}

/**
 * The target an explicit run entry stands for. A hosted chat row is selected
 * as its chat before the workspace renders, and has no terminal to land on.
 * Any other run, including one under a development chat tab, is its terminal.
 */
function explicitRunTarget(bucket: string, runId: string): StudioWorkspaceTarget {
  const workspace = useClientStore.getState().workspaces[bucket];
  return workspace?.active === "chat" && workspace.activeChatRunId === runId &&
    isListedHostedChat(bucket, runId)
    ? {
      kind: "chat", agentRunId: runId,
      ...(workspace.preserveChatOutsideActivity ? { preserveOutsideActivity: true } : {}),
    }
    : { kind: "terminal", agentRunId: runId };
}

export function useStudioWorkspaceRestoration({
  bucket,
  projectId,
  moduleId,
  owner,
  setActive,
  requestedSurfaceRef,
  requestedTerminalRef,
  rememberPendingTerminalRef,
  excludedRunIds,
  workspaceActive,
  explicitTerminalRunId = null,
}: {
  bucket: string | null;
  projectId: string | null;
  moduleId: string | null;
  owner: ForegroundOwner;
  setActive: (bucket: string, active: TabKind) => void;
  requestedSurfaceRef: MutableRefObject<TaskWorkspaceTabIdentity | null>;
  requestedTerminalRef: MutableRefObject<string | null>;
  rememberPendingTerminalRef: MutableRefObject<PendingTerminalTarget | null>;
  excludedRunIds: ReadonlySet<string>;
  workspaceActive: boolean;
  /**
   * The run this workspace was entered for, when the caller already chose one
   * (clicking a Conversations row). Durable restoration must not override it.
   */
  explicitTerminalRunId?: string | null;
}) {
  const restoreRequestRef = useRef<{
    bucket: string;
    generation: number;
    target: StudioWorkspaceTarget;
  } | null>(null);
  const restoreGenerationRef = useRef(0);
  const cancelRestoration = useCallback(() => {
    ++restoreGenerationRef.current;
    restoreRequestRef.current = null;
    requestedSurfaceRef.current = null;
    requestedTerminalRef.current = null;
    rememberPendingTerminalRef.current = null;
  }, [rememberPendingTerminalRef, requestedSurfaceRef, requestedTerminalRef]);

  // Local actions and external explicit navigation share completion authority.
  // Read Apollo synchronously so a public action revokes old permits even before
  // React commits, including a repeated focus of the same remembered run.
  const captureIntent = useCallback(() => {
    const generation = restoreGenerationRef.current;
    const externalRevision = bucket
      ? useClientStore.getState().workspaces[bucket]?.explicitIntentRevision ?? 0
      : 0;
    return () => generation === restoreGenerationRef.current && (!bucket ||
      (useClientStore.getState().workspaces[bucket]?.explicitIntentRevision ?? 0) === externalRevision);
  }, [bucket]);

  const isCurrentRestoration = useCallback((expectedBucket: string, generation: number) => {
    const request = restoreRequestRef.current;
    if (request?.bucket !== expectedBucket || request.generation !== generation ||
      generation !== restoreGenerationRef.current) return false;
    // External run-navigation actions publish their explicit durable target
    // before selecting it. Honor that intent without replaying restoration.
    if (!sameTarget(readStudioWorkspaceTarget(expectedBucket), request.target)) {
      cancelRestoration();
      return false;
    }
    return true;
  }, [cancelRestoration]);

  // Identity of the current workspace entry. Each entry, including retained
  // visibility reentry, issues a fresh restoration request; consumers that
  // settle requests from unchanged hydrated inputs rerun when it changes.
  const restorationEntry = useMemo(
    () => ({}),
    [bucket, projectId, moduleId, owner, explicitTerminalRunId, workspaceActive],
  );

  // Invalidate the previous entry before hydration/reconciliation can commit.
  // Cleanup also distinguishes A→B→A, retained visibility reentry and disposal.
  // Hidden workspaces may hydrate selection (including scratch startup), but
  // presentation changes invalidate action completion and create a fresh epoch.
  useLayoutEffect(() => {
    cancelRestoration();
    const generation = restoreGenerationRef.current;
    if (!bucket || owner !== "studio") return cancelRestoration;
    // Identity-only conversation entry owns selection just like a remembered
    // target. Resolve it through the same Apollo seam after session projection.
    const target: StudioWorkspaceTarget | null = explicitTerminalRunId
      ? explicitRunTarget(bucket, explicitTerminalRunId)
      : readStudioWorkspaceTarget(bucket);
    if (!target) return cancelRestoration;
    if (explicitTerminalRunId) rememberStudioWorkspaceTarget(bucket, target);
    // A hosted chat entered from its row is already shown (perhaps only
    // previewed), and one already listed is shown at once. A chat target
    // that is not listed yet waits on Details for the ticket read
    // (`useChatTargetRestoration`).
    if (target.kind === "chat") {
      const workspace = useClientStore.getState().workspaces[bucket];
      if (explicitTerminalRunId) return cancelRestoration;
      if (isListedHostedChat(bucket, target.agentRunId)) {
        if (workspace?.active !== "chat" || workspace.activeChatRunId !== target.agentRunId) {
          useClientStore.getState().selectChatRun(bucket, target.agentRunId, {
            preserveOutsideActivity: target.preserveOutsideActivity,
          });
        }
        return cancelRestoration;
      }
    }
    // Keep Details visible while durable targets hydrate.
    restoreRequestRef.current = { bucket, generation, target };
    setActive(bucket, "details");
    if (target.kind === "details" || target.kind === "changes") {
      restoreRequestRef.current = null;
      setActive(bucket, target.kind);
    }
    return cancelRestoration;
  }, [
    restorationEntry,
    bucket,
    owner,
    explicitTerminalRunId,
    cancelRestoration,
    setActive,
  ]);

  const restoreTerminalTarget = useCallback(
    (
      expectedBucket: string,
      generation: number,
      fallbackWhenMissing: boolean,
    ): void => {
      const request = restoreRequestRef.current;
      if (
        owner !== "studio" ||
        request?.bucket !== expectedBucket ||
        request.generation !== generation ||
        !isCurrentRestoration(expectedBucket, generation) ||
        request.target.kind !== "terminal"
      ) {
        return;
      }
      const sessionId = useTerminalStore.getState().sessionByRun[
        request.target.agentRunId
      ];
      const session = sessionId
        ? useTerminalStore.getState().sessions[sessionId]
        : null;
      if (
        session &&
        session.agentRunId === request.target.agentRunId &&
        bucketOfMeta(session) === expectedBucket &&
        !excludedRunIds.has(request.target.agentRunId)
      ) {
        // Explicit entry settles on its projected session. Remembered targets
        // keep late eligibility validation pending until reads resolve.
        if (explicitTerminalRunId || fallbackWhenMissing) restoreRequestRef.current = null;
        useWorkspaceTabsStore.getState().tabSelected(expectedBucket, sessionId);
        setActive(expectedBucket, "terminal");
        return;
      }
      // An explicit entry can precede its session projection even when older
      // reads are resolved. Keep that intent pending until it is superseded.
      if (explicitTerminalRunId || !fallbackWhenMissing) return;
      restoreRequestRef.current = null;
      setActive(expectedBucket, "details");
      rememberStudioWorkspaceTarget(expectedBucket, { kind: "details" });
    },
    [excludedRunIds, explicitTerminalRunId, isCurrentRestoration, owner, setActive],
  );

  return {
    restorationEntry,
    restoreRequestRef,
    restoreGenerationRef,
    restoreTerminalTarget,
    cancelRestoration,
    isCurrentRestoration,
    captureIntent,
  };
}

export function useStudioDocumentRestoration({
  bucket,
  owner,
  documents,
  documentsFetched,
  restorationEntry,
  restoreRequestRef,
  restoreGenerationRef,
  isCurrentRestoration,
  setActive,
  setActiveDoc,
}: {
  bucket: string | null;
  owner: ForegroundOwner;
  documents: readonly DesignDoc[];
  documentsFetched: boolean;
  /** Changes with each entry so an already-hydrated document settles its fresh request. */
  restorationEntry: object;
  restoreRequestRef: MutableRefObject<{
    bucket: string;
    generation: number;
    target: StudioWorkspaceTarget;
  } | null>;
  restoreGenerationRef: MutableRefObject<number>;
  isCurrentRestoration: (bucket: string, generation: number) => boolean;
  setActive: (bucket: string, active: "details") => void;
  setActiveDoc: (bucket: string, documentId: string) => void;
}): void {
  useEffect(() => {
    if (!bucket || !documentsFetched) return;
    const request = restoreRequestRef.current;
    if (
      owner !== "studio" ||
      request?.bucket !== bucket ||
      request.generation !== restoreGenerationRef.current ||
      !isCurrentRestoration(bucket, request.generation) ||
      request.target.kind !== "doc"
    ) {
      return;
    }
    const relPath = request.target.relPath;
    const target = documents.find(
      (document) => document.rel_path === relPath,
    );
    restoreRequestRef.current = null;
    if (target) setActiveDoc(bucket, target.id);
    else {
      setActive(bucket, "details");
      rememberStudioWorkspaceTarget(bucket, { kind: "details" });
    }
  }, [
    bucket,
    documents,
    documentsFetched,
    restorationEntry,
    owner,
    isCurrentRestoration,
    restoreGenerationRef,
    restoreRequestRef,
    setActive,
    setActiveDoc,
  ]);
}

