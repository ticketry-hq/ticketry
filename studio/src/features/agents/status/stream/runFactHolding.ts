import {
  applyAgentRunActivity,
  applyAgentRunState,
  upsertAgentRun,
  writeAgentRunHostFacts,
} from "../apolloHolding";
import { isChatHostedRun } from "../holdingRunHost";
import type { StatusFact } from "./statusFacts";

export type RunStatusApplyResult = "applied" | "unknown_run" | "not_run_fact";

/**
 * Write one run fact to the shared run holding, and nothing else. Terminal
 * tabs and the Conversations list are the desktop's own; its wrapper settles
 * them, and a reader without either (the phone) uses this directly.
 */
export function writeRunFact(fact: StatusFact | null): RunStatusApplyResult {
  if (fact?.family === "agent_run_activity") {
    // A chat run's activity is the watcher's "active outside Ticketry" mark,
    // usually on an ended run the holding does not keep. A ticket chat the
    // holding does keep takes the mark and its reopening (closed_at cleared)
    // as is; one it never had is not worth a resync.
    if (isChatHostedRun(fact.run)) {
      applyAgentRunActivity(fact.run);
      writeAgentRunHostFacts(fact.run.agent_run_id, {
        outside_activity_at: fact.run.outside_activity_at ?? null,
        closed_at: fact.run.closed_at ?? null,
      });
      return "applied";
    }
    return applyAgentRunActivity(fact.run) ? "applied" : "unknown_run";
  }
  if (fact?.family !== "agent_run") return "not_run_fact";
  if (fact.run) upsertAgentRun(fact.run);
  return applyAgentRunState(
    fact.agentRunId,
    fact.state,
    fact.occurredAt,
    fact.exitCode,
    fact.effectiveState,
    fact.attentionReason,
  ) ? "applied" : "unknown_run";
}
