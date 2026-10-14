/**
 * Converging exactly the worktree holding a fact describes.
 *
 * One top-level Work Item owns one checkout, so a `worktree.changed` or
 * `worktree.deleted` fact names one owner and exactly one holding has to be
 * re-read. Invalidating the whole `["worktrees", "status"]` prefix would work,
 * and would also refetch every other task's worktree a person has open — each
 * of which costs a real `git status` in the Rust runtime. Publishing the owner
 * in the fact exists precisely so that does not have to happen.
 *
 * A holding is matched two ways, because a child view shares its parent's
 * checkout and may have been keyed before the owner was known:
 *
 *   - by key, for every view that already derived this owner, and
 *   - by the owner the cached status itself reports, which is authoritative and
 *     covers a view keyed under an intermediate ancestor.
 *
 * Facts are batched for the same reason WorkItem and document facts are: a
 * create followed by a reconciliation publishes several in a row about the same
 * checkout, and each would otherwise cost its own live Git read.
 *
 * A removal is invalidated rather than evicted. The cache entry is the *status
 * of a Work Item*, which still exists and still has an answer — `none` — after
 * the checkout is gone. Evicting it would blank the block instead of showing
 * that answer.
 */
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { WorktreeRunRecoveryDocument } from "../../worktrees/generated/worktreeRunRecovery.documents";
import { invalidateModuleInspections } from "../../../module-manager";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { CurrentWorktreesDocument } from "../../worktrees/generated/currentWorktrees.documents";
import { ModuleVersionControlDocument } from "../../worktrees/generated/moduleVersionControl.documents";
import {
  WorktreeStatusDocument,
  type WorktreeStatusQuery,
} from "../../worktrees/generated/worktreeStatus.documents";

export const WORKTREE_INVALIDATION_WINDOW_MS = 50;
const MERGE_QUEUE_READS = [
  "ExecutionModuleMergeQueueItems",
  "ExecutionModuleMergeQueueRuns",
  "ExecutionModuleMergeQueueAttempts",
];

export interface WorktreeInvalidator {
  /** Queue one owner. Repeats inside the window cost one refetch. */
  record(topLevelTaskId: string): void;
  recordPipeline(workItemId: string): void;
  /** Apply everything queued now, ignoring the window. */
  flush(): void;
  /** Drop everything queued; used when the feed stops or switches project. */
  cancel(): void;
}

export function createWorktreeInvalidator(
  windowMs: number = WORKTREE_INVALIDATION_WINDOW_MS,
): WorktreeInvalidator {
  const pending = new Set<string>();
  const pipelines = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | null = null;

  const flush = () => {
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
    const owners = [...pending];
    pending.clear();
    const pipelineOwners = [...pipelines];
    pipelines.clear();
    if (owners.length > 0 || pipelineOwners.length > 0) {
      if (owners.length > 0) void invalidateModuleInspections().catch(() => {});
      void studioApolloClient().refetchQueries({
        include: "active",
        updateCache(cache) {
          if (owners.length > 0) cache.evict({ id: "ROOT_QUERY", fieldName: "worktrees" });
        },
        onQueryUpdated(observableQuery) {
          // A changed child may release the holder or reorder other waiters,
          // so refresh the visible module queue as well as that child's row.
          if (pipelineOwners.length > 0 && MERGE_QUEUE_READS.includes(observableQuery.queryName ?? "")) {
            return observableQuery.refetch();
          }
          if (observableQuery.queryName === "WorktreeRunRecovery") {
            const taskId = observableQuery.variables.taskId as string;
            return pipelineOwners.some((owner) => compactWorktrackerId(owner) === compactWorktrackerId(taskId))
              ? observableQuery.refetch() : false;
          }
          if (owners.length === 0) return false;
          // Owner facts omit module identity; refresh mounted module summaries
          // so retained checkout evidence also reaches the Changes switcher.
          if (observableQuery.queryName === "ModuleVersionControl") return observableQuery.refetch();
          if (observableQuery.queryName === "CurrentWorktrees") return observableQuery.refetch();
          if (observableQuery.queryName !== "WorktreeStatus") return false;
          const variables = observableQuery.variables as { taskId?: unknown };
          const data = observableQuery.getCurrentResult().data as
            | WorktreeStatusQuery
            | undefined;
          const taskId = typeof variables.taskId === "string" ? compactWorktrackerId(variables.taskId) : null;
          const reportedOwner = data?.worktree_status.top_level_task_id;
          const matches = owners.some((owner) => compactWorktrackerId(owner) === taskId
            || (reportedOwner != null && compactWorktrackerId(owner) === compactWorktrackerId(reportedOwner)));
          return matches ? observableQuery.refetch() : false;
        },
      }).catch(() => undefined);
    }
  };

  return {
    record(topLevelTaskId) {
      pending.add(topLevelTaskId);
      timer ??= setTimeout(flush, windowMs);
    },
    recordPipeline(workItemId) {
      pipelines.add(workItemId);
      // Merge updates the owner's lifecycle without a separate worktree fact.
      // Refresh its mounted status (including shared descendants) and lists.
      pending.add(workItemId);
      timer ??= setTimeout(flush, windowMs);
    },
    flush,
    cancel() {
      pending.clear();
      pipelines.clear();
      if (timer) {
        clearTimeout(timer);
        timer = null;
      }
    },
  };
}

/**
 * Re-read every visible worktree holding.
 *
 * Used at the boundaries where no individual fact can be trusted to have been
 * seen — a reconnect that replayed from a retained cursor, and a cursor reset —
 * because live Git state can have moved while the stream was gone without any
 * fact this client received saying so.
 */
export function refreshWorktreeHoldings(): Promise<void> {
  return Promise.all([invalidateModuleInspections(), studioApolloClient().refetchQueries({
    include: [WorktreeStatusDocument, CurrentWorktreesDocument, ModuleVersionControlDocument, WorktreeRunRecoveryDocument, ...MERGE_QUEUE_READS],
    updateCache(cache) {
      cache.evict({ id: "ROOT_QUERY", fieldName: "worktrees" });
    },
  })]).then(() => undefined);
}
