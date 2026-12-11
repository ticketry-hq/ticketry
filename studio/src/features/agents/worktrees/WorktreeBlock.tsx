import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useQuery } from "@apollo/client/react";
import {
  adaptWorktreeStatus,
  type WorktreeStatusPayload,
} from "./internal/statusTransport";
import {
  newOperationId,
  requestWorktreeCreate,
} from "./internal/createTransport";
import { requestWorktreeDiscard } from "./internal/discardTransport";
import { studioApolloClient } from "../../../shared/apollo/client";
import { WorktreeStatusDocument } from "./generated/worktreeStatus.documents";
import { writeWorktreeStatus } from "./internal/writeWorktreeStatus";
import { studioRuntime } from "../../../runtime";
import { useModalStore } from "../../../shared/modal/modalStore";
import { chatAvailable } from "../../agent-chat";
import { useModalOcclusionActive } from "../terminal";
import { IconGitBranch } from "../../../shared/ui/icons";
import { editionHas } from "../../../shared/config/edition";
import { useWorktreeLiveRunCount } from "./useWorktreeLiveRunCount";
import { WorktreeRunRecovery } from "./WorktreeRunRecovery";
import { WorktreeSummary } from "./WorktreeSummary";
import { useWorktreeTrust } from "./useWorktreeTrust";
import Popover from "../../../shared/ui/Popover";

interface WorktreeBlockProps {
  taskId: string;
  parentId?: string | null;
  moduleId?: string | null;
  onViewChanges?: () => void;
}

/**
 * Opt-in worktree surface (ticket #589). The selected issue document owns its
 * placement for every task workspace host.
 *
 * A compact toolbar control over the server's discriminated WorktreeStatus:
 *   - none      → a "+ Worktree" button (the opt-in),
 *   - worktree  → a branch chip that opens Changes, with a details popover
 *                 holding base/clean·dirty/ahead·behind, the path and removal,
 *   - conflict  → the same chip in the danger tone (primary untouched),
 *   - no_repo   → nothing; runs use the module path.
 *
 * Work Item completion does not mutate this checkout. Query owns status reads;
 * Create and Discard each write their own authoritative response through the
 * key.
 *
 * Discard stays explicitly confirmed: the first click asks, and only the
 * second one sends. The request itself carries no path, branch, or repository
 * — the runtime removes exactly the checkout Ticketry indexed.
 */
export function WorktreeBlock({
  taskId,
  parentId,
  moduleId,
  onViewChanges,
}: WorktreeBlockProps) {
  const [busy, setBusy] = useState(false);
  const [mutationError, setMutationError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [focusAfterLink, setFocusAfterLink] = useState<{ taskId: string; target: "details" | "adopt" } | null>(null);
  const createRef = useRef<HTMLButtonElement>(null);
  const adoptRef = useRef<HTMLButtonElement>(null);
  const detailsRef = useRef<HTMLButtonElement>(null);
  const occluded = useModalOcclusionActive();
  const runtime = studioRuntime();
  const canLinkT3 = runtime.platform === "desktop" && Boolean(runtime.t3WorktreeAdoption);

  const client = studioApolloClient();
  const statusQuery = useQuery(WorktreeStatusDocument, {
    client,
    variables: { taskId },
  });
  const reportedStatus = statusQuery.data
    ? adaptWorktreeStatus(
      statusQuery.data.worktree_status as WorktreeStatusPayload,
    )
    : null;
  const status = reportedStatus?.ephemeral && !editionHas("parallelSubtreeRuns")
    ? null
    : reportedStatus;
  const isAdopted = status?.adopted_from_t3 === true;
  const worktreePath = status?.kind === "worktree" ? status.path ?? null : null;
  const { trustError, trustBusy, retryTrust } = useWorktreeTrust(taskId, status?.kind ?? null, worktreePath);
  const error =
    trustError ?? mutationError ??
    (statusQuery.error ? "Could not load worktree status" : null);

  useEffect(() => {
    setConfirming(false);
    setMutationError(null);
  }, [moduleId, parentId, taskId]);

  const onCreate = async () => {
    setBusy(true);
    setMutationError(null);
    // One identity per intent: a retry of this click is the same operation and
    // converges on the same worktree rather than cutting a second branch.
    const operationId = newOperationId();
    try {
      const created = await requestWorktreeCreate(taskId, operationId);
      writeWorktreeStatus(client, taskId, created);
    } catch {
      setMutationError("Create failed");
    } finally {
      setBusy(false);
    }
  };

  const onDiscard = async () => {
    if (discardDisabled || isAdopted || !canManage) return;
    setBusy(true);
    setMutationError(null);
    // One identity per confirmed intent: a retry of this click replays the
    // same durable removal rather than throwing anything else away.
    const operationId = newOperationId();
    try {
      const result = await requestWorktreeDiscard(taskId, operationId);
      setConfirming(false);
      // The mutation's own response is authoritative for this window; a
      // transport that cannot answer with one falls back to a refetch.
      if (result.status) {
        writeWorktreeStatus(client, taskId, result.status);
      } else {
        await statusQuery.refetch();
      }
    } catch (cause) {
      const reason = cause instanceof Error ? cause.message : "Could not discard the worktree.";
      setMutationError(`Discard failed: ${reason}`);
    } finally {
      setBusy(false);
    }
  };

  const isWorktree = status?.kind === "worktree";
  const liveRunCount = useWorktreeLiveRunCount(status?.top_level_task_id ?? taskId);
  const discardDisabled = busy || Boolean(status?.ephemeral && liveRunCount > 0);
  const isRunWorktree = Boolean(status?.ephemeral) && !isAdopted && !status?.is_shared && editionHas("parallelSubtreeRuns");
  const canManage = isWorktree && !status.is_shared;
  const canAdopt = canLinkT3 && chatAvailable() && status?.kind === "none" && !status.is_shared;
  const tone = !isWorktree
    ? "bg-text-muted"
    : status.conflict
      ? "bg-lifecycle-danger"
      : status.dirty || (isRunWorktree && status.state === "integrated" && Boolean(status.reason))
        ? "bg-lifecycle-attention"
        : "bg-lifecycle-success";

  useLayoutEffect(() => {
    if (!focusAfterLink || occluded) return;
    if (focusAfterLink.taskId === taskId) {
      const target = focusAfterLink.target === "details" ? detailsRef.current : adoptRef.current ?? createRef.current;
      if (!target) return;
      if (!target.closest("[hidden], [inert]")) target.focus();
    }
    setFocusAfterLink(null);
  }, [focusAfterLink, occluded, isWorktree, canAdopt, taskId]);

  function openT3WorktreeDialog(action: "adopt" | "unlink") {
    const modal = useModalStore.getState();
    if (busy || modal.modalStack.length > 0) return;
    (action === "adopt" ? adoptRef : detailsRef).current?.focus();
    modal.pushModal({
      type: "t3-worktree-link",
      payload: {
        taskId,
        action,
        onWorktreeChanged: () => setFocusAfterLink({ taskId, target: action === "adopt" ? "details" : "adopt" }),
      },
    });
  }

  function renderDiscard(): React.ReactNode {
    if (confirming) {
      return (
        <div className="flex items-center gap-2 text-xs">
          <span className="text-text-muted">Discard — work is thrown away?</span>
          <button
            type="button"
            disabled={discardDisabled}
            onClick={onDiscard}
            className="border border-lifecycle-danger px-2 py-0.5 text-lifecycle-danger hover:bg-pane-bg disabled:opacity-50"
          >
            Yes, discard
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => setConfirming(false)}
            className="border border-pane-border px-2 py-0.5 text-text-muted hover:text-text-primary"
          >
            Cancel
          </button>
        </div>
      );
    }
    return (
      <button
        type="button"
        disabled={discardDisabled}
        onClick={() => setConfirming(true)}
        className="border border-pane-border px-2 py-0.5 text-xs text-text-muted hover:border-lifecycle-danger hover:text-lifecycle-danger disabled:opacity-50"
      >
        Discard
      </button>
    );
  }

  // Nothing to offer until status loads, or when the module has no repository.
  if (!error && status?.kind !== "none" && !isWorktree) return null;

  return (
    <div
      className="inline-flex flex-wrap items-center gap-2 text-sm"
      data-testid="worktree-block"
    >
      {status?.kind === "none" && (
        <button
          ref={createRef}
          type="button"
          disabled={busy}
          onClick={onCreate}
          title="Create an isolated worktree for this item"
          className="inline-flex h-7 items-center gap-1.5 border border-pane-border px-2.5 text-sm text-text-primary hover:border-focus-accent disabled:opacity-50"
        >
          <IconGitBranch size={14} className="text-text-muted" />
          {busy ? "Creating…" : "+ Worktree"}
        </button>
      )}
      {canAdopt && (
        <button ref={adoptRef} type="button" disabled={busy}
          onClick={() => openT3WorktreeDialog("adopt")}
          className="inline-flex h-7 items-center border border-pane-border px-2.5 text-sm text-text-primary hover:border-focus-accent disabled:opacity-50">
          Adopt from T3 Code…
        </button>
      )}
      {isWorktree && (
        <span className="inline-flex h-7 items-stretch border border-pane-border">
          {isRunWorktree && <span className="self-center px-2 text-xs text-text-muted">Parallel run worktree</span>}
          {isAdopted && <span className="self-center px-2 text-xs text-text-muted" role="status">Linked from T3 Code</span>}
          <button
            type="button"
            onClick={onViewChanges}
            disabled={!onViewChanges}
            aria-label={`View changes on ${status.branch ?? "worktree"}`}
            title="View changes"
            className="inline-flex min-w-0 items-center gap-2 px-2.5 hover:bg-pane-title"
          >
            <span className={`h-2 w-2 flex-none ${tone}`} aria-hidden="true" />
            <IconGitBranch size={14} className="flex-none text-text-muted" />
            <span className="max-w-[14rem] truncate font-mono text-sm text-text-primary">
              {status.branch ?? "Worktree"}
            </span>
            {!status.is_shared && !status.conflict && (
              <span className="font-mono text-xs text-text-muted">
                ↑{status.ahead ?? 0} ↓{status.behind ?? 0}
              </span>
            )}
          </button>
          <Popover
            align="right"
            trigger={({ open, onClick }) => (
              <button
                ref={detailsRef}
                type="button"
                aria-label={open ? "Hide worktree details" : "Show worktree details"}
                aria-expanded={open}
                onClick={onClick}
                className="h-full border-l border-pane-border px-2 text-base leading-none text-text-secondary hover:bg-pane-title hover:text-text-primary"
              >
                ⋯
              </button>
            )}
          >
            {(closePopover) => (
              <div className="w-80 space-y-2 px-3 py-2 text-xs" data-testid="worktree-details">
                <WorktreeSummary status={status} runWorktree={isRunWorktree} />
                {status.is_shared && (
                  <div className="text-text-muted">
                    Shares the worktree owned by work item ({status.top_level_task_id}).
                  </div>
                )}
                {status.path && (
                  <div className="break-all font-mono text-text-primary">{status.path}</div>
                )}
                {status.conflict && (
                  <div className="text-text-muted">
                    Resolve and commit the conflict in this worktree. The primary checkout and work item state stay unchanged.
                  </div>
                )}
                {isRunWorktree && status.path && <WorktreeRunRecovery taskId={taskId} path={status.path} onViewChanges={onViewChanges} />}
                {canManage && !isAdopted && renderDiscard()}
                {canManage && isAdopted && canLinkT3 && (
                  <button type="button" disabled={busy}
                    onClick={() => {
                      closePopover();
                      openT3WorktreeDialog("unlink");
                    }}
                    className="border border-pane-border px-2 py-0.5 text-xs text-text-primary hover:border-focus-accent disabled:opacity-50">
                    Unlink worktree
                  </button>
                )}
              </div>
            )}
          </Popover>
        </span>
      )}
      {error ? <span className="text-xs text-lifecycle-danger">{error}</span> : null}
      {trustError ? (
        <button
          type="button"
          disabled={trustBusy}
          onClick={retryTrust}
          className="border border-pane-border px-2 py-0.5 text-xs text-text-primary disabled:opacity-50"
        >
          Retry trust
        </button>
      ) : null}
    </div>
  );
}
