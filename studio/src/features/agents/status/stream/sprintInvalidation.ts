import { compactWorktrackerId, publicWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { editionHas } from "../../../../shared/config/edition";
import { PlanningGraphDocument, refreshPlanningGraph } from "../../../planning-graph";
import { refreshSprintChoices } from "../../../sprints";

/** Re-read even an inactive graph, and invalidate retained sprint-choice pages. */
export async function refreshSprintHoldings(projectId: string): Promise<void> {
  if (!editionHas("sprintPlanning")) return;
  refreshSprintChoices(projectId);
  const client = studioApolloClient();
  const cachedIds = [...new Set([publicWorktrackerId(projectId), compactWorktrackerId(projectId)])]
    .filter((id) => client.readQuery({ query: PlanningGraphDocument, variables: { projectId: id } }));
  await Promise.all(cachedIds.map((id) => refreshPlanningGraph(client, id)));
}

/** One project refresh per fact batch; no sprint records are held outside Apollo. */
export function createSprintInvalidator(windowMs = 50) {
  const pending = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | null = null;
  let epoch = 0;
  const flush = () => {
    const flushEpoch = epoch;
    if (timer) clearTimeout(timer);
    timer = null;
    const projects = [...pending];
    pending.clear();
    for (const projectId of projects) {
      // The status cursor already advanced; retain debt for the next flush
      // (including reconnect catch-up), without looping while offline.
      void refreshSprintHoldings(projectId).catch(() => {
        if (flushEpoch === epoch) pending.add(projectId);
      });
    }
  };
  return {
    record(projectId: string) {
      pending.add(publicWorktrackerId(projectId));
      timer ??= setTimeout(flush, windowMs);
    },
    flush,
    cancel() {
      // A late rejection from before reset/stop must not resurrect canceled work.
      epoch += 1;
      pending.clear();
      if (timer) clearTimeout(timer);
      timer = null;
    },
  };
}
