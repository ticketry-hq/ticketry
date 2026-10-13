import { useQuery } from "@apollo/client/react";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { WorktreeRunRecoveryDocument } from "./generated/worktreeRunRecovery.documents";

export function WorktreeRunRecovery({ taskId, path, onViewChanges }: {
  taskId: string; path: string; onViewChanges?: () => void;
}) {
  const { data } = useQuery(WorktreeRunRecoveryDocument, {
    client: studioApolloClient(), fetchPolicy: "network-only", variables: { taskId: compactWorktrackerId(taskId), checkoutPath: path },
  });
  const held = data?.stagePipelineRuns.nodes[0];
  if (!held || held.status !== "held") return null;
  let atMerge = false;
  try {
    const snapshot = JSON.parse(held.pipelineSnapshot) as { steps?: { kind?: string }[] };
    atMerge = snapshot.steps?.[held.currentStepIndex]?.kind === "merge";
  } catch { /* A malformed historical snapshot cannot claim a Merge hold. */ }
  if (!atMerge) return null;
  return (
    <div className="space-y-1">
      <div className="text-lifecycle-attention">Held at Merge</div>
      {held.heldReason && <div className="text-text-muted">{held.heldReason}</div>}
      <button type="button" onClick={onViewChanges} disabled={!onViewChanges}
        className="border border-pane-border px-2 py-0.5 text-text-primary disabled:opacity-50">Open Changes</button>
    </div>
  );
}
