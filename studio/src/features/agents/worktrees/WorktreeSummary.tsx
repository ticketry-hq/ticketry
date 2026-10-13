import type { WorktreeStatus } from "./internal/types";

export function WorktreeSummary({ status, runWorktree }: { status: WorktreeStatus; runWorktree: boolean }) {
  if (status.is_shared) return <div className="text-text-muted">Shared with its parent work item</div>;
  if (!runWorktree && status.conflict) return <div className="text-lifecycle-danger">Conflict, resolve before shipping</div>;
  const integrated = runWorktree && status.state === "integrated";
  return (
    <div className="flex flex-wrap gap-x-4 gap-y-1 text-text-muted">
      {runWorktree && <span className="font-mono">base {status.base_branch ?? "base"}@{status.base_commit?.slice(0, 7) ?? "unknown"}</span>}
      <span className={status.dirty ? "text-lifecycle-attention" : "text-lifecycle-success"}>{status.dirty ? "Dirty" : "Clean"}</span>
      <span>↑{status.ahead ?? 0} ↓{status.behind ?? 0} vs {status.base_branch ?? "base"}</span>
      {integrated && <span>{status.reason === "Work after integration" ? "Work after integration" : "Integrated · cleanup pending"}</span>}
      {status.conflict && <span className="text-lifecycle-danger">Conflict, resolve before shipping</span>}
      {!status.conflict && <span>{runWorktree ? "Removed after its Merge step integrates" : "Completion keeps the worktree"}</span>}
    </div>
  );
}
