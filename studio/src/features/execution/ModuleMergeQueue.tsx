import { editionHas } from "../../shared/config/edition";
import { useModuleMergeQueue } from "./useModuleMergeQueue";

export interface ModuleMergeQueueProps { moduleId: string }

export function ModuleMergeQueue({ moduleId }: ModuleMergeQueueProps) {
  const { queue, loading, error } = useModuleMergeQueue(moduleId);
  if (!editionHas("stagePipelines")) return null;
  return <section data-testid="module-merge-queue" className="mt-3 border border-[var(--border)] p-3 text-sm">
    <h3 className="mb-2 font-medium">Merge queue</h3>
    {error ? <p role="alert">Merge queue is unavailable.</p>
      : queue.length ? <ol aria-label="Merge queue" className="space-y-1">{queue.map((row) =>
        <li key={row.attempt.id}>{row.issueKey} · {row.isHolder ? "merging" : `#${row.queuePosition} in merge queue`}
          {row.attempt.mergePhase === "blocked_on_base" && " · paused because the base checkout is dirty"}</li>)}</ol>
        : <p className="text-[var(--text-secondary)]">{loading ? "Loading merge queue…" : "No children waiting to merge."}</p>}
  </section>;
}
