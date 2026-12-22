import type { RunStatusEventFrame } from "../types";
import {
  applyAgentRunActivity,
  applyAgentRunState,
  upsertAgentRun,
  retainRestoredAgentRun,
  writeAgentRunHostFacts,
} from "../apolloHolding";
import { isChatHostedRun } from "../holdingRunHost";
import { readStatusFact, type StatusFact } from "./statusFacts";
import {
  refreshTerminalHoldingsAfterWrite,
  settleTerminalHolding,
} from "./terminalInvalidation";

export type RunStatusApplyResult = "applied" | "unknown_run" | "not_run_fact";

export function applyRunStatusFact(fact: StatusFact | null): RunStatusApplyResult {
  if (fact?.family !== "agent_run" && fact?.family !== "agent_run_activity") {
    return "not_run_fact";
  }
  if (fact.family === "agent_run_activity") {
    if (isChatHostedRun(fact.run)) {
      applyAgentRunActivity(fact.run);
      const found = writeAgentRunHostFacts(fact.run.agent_run_id, {
        outside_activity_at: fact.run.outside_activity_at ?? null,
        closed_at: fact.run.closed_at ?? null,
        reopened_at: fact.run.reopened_at ?? null,
      }, fact.occurredAt);
      if (!found) retainRestoredAgentRun(fact.run);
      void refreshTerminalHoldingsAfterWrite().catch((error: unknown) =>
        console.error("[chat] Could not refresh chat lists after host activity", error)
      );
      return "applied";
    }
    if (!applyAgentRunActivity(fact.run)) return "unknown_run";
    return "applied";
  }
  if (fact.run) upsertAgentRun(fact.run);
  if (!applyAgentRunState(
    fact.agentRunId,
    fact.state,
    fact.occurredAt,
    fact.exitCode,
    fact.effectiveState,
    fact.attentionReason,
  )) return "unknown_run";
  if (fact.terminalOutcome) settleTerminalHolding(fact.agentRunId);
  return "applied";
}

export function applyRunStatusFrame(frame: RunStatusEventFrame): RunStatusApplyResult {
  return applyRunStatusFact(readStatusFact(frame));
}
