import { editionHas } from "../../shared/config/edition";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { useModuleMergeQueue } from "../execution/useModuleMergeQueue";

export interface StagePipelineProgressProps {
  issueId: string;
  moduleId: string;
}

export function StagePipelineProgress(props: StagePipelineProgressProps) {
  return editionHas("stagePipelines") ? <CorePipelineProgress {...props} /> : null;
}

function CorePipelineProgress({ issueId, moduleId }: StagePipelineProgressProps) {
  const { runs, attempts, queue, error } = useModuleMergeQueue(moduleId);
  const pipeline = runs.filter((run) => run.issueId === compactWorktrackerId(issueId))
    .sort((left, right) => right.createdAt.localeCompare(left.createdAt) || right.id.localeCompare(left.id))[0];
  const attempt = pipeline && attempts.filter((row) => row.pipelineRunId === pipeline.id && row.stepIndex <= pipeline.currentStepIndex)
    .sort((left, right) => right.attemptNumber - left.attemptNumber || right.updatedAt.localeCompare(left.updatedAt))[0];
  if (error || !pipeline || !attempt) return null;
  const position = queue.find((row) => row.attempt.id === attempt.id)?.queuePosition;
  const holder = queue.find((row) => row.isHolder)?.issueKey;
  return <section aria-label="Pipeline progress" className="mt-3 border border-[var(--border)] p-3 text-sm">
    <div data-testid="pipeline-merge-step" className="flex flex-col gap-1">
      <strong>Merge</strong>
      {pipeline.status === "held" && <span>held</span>}
      {pipeline.status === "held" && pipeline.heldReason && <p>{pipeline.heldReason}</p>}
      {attempt.status === "failed" ? <span>failed attempt {attempt.attemptNumber} of 3</span> : <>
      {attempt.mergePhase === "integrated" && <span>integrated{attempt.integratedRange ? ` · ${attempt.integratedRange}` : ""}</span>}
      {attempt.mergePhase === "blocked_on_base" && <span>paused because the base checkout is dirty</span>}
      {attempt.mergePhase === "integrating" && <span>integrating</span>}
      {attempt.mergePhase === "checking" && <span>re-running checks</span>}
      {attempt.mergePhase === "verifying" && <span>verifying checkout</span>}
      {attempt.mergePhase === "rebasing" && <span>rebasing</span>}
      {attempt.mergePhase === "waiting_for_turn" && <span>
        {position ? `#${position} in merge queue` : "Waiting for merge turn"}{holder ? ` · ${holder} merging` : ""}
      </span>}
      </>}
      {attempt.status === "failed" && (attempt.output || attempt.failureReason) && <details>
        <summary className="cursor-pointer">Last failure output</summary>
        <pre className="mt-2 whitespace-pre-wrap break-words text-xs">{attempt.output || attempt.failureReason}</pre>
      </details>}
    </div>
  </section>;
}
