import type { RunStatusEventFrame } from "../types";
import {
  applyAgentRunActivity,
  applyAgentRunState,
  upsertAgentRun,
  writeAgentRunHostFacts,
} from "../apolloHolding";
import { isChatHostedRun } from "../holdingRunHost";
import { readStatusFact, type StatusFact } from "./statusFacts";
import {
  refreshTerminalHoldings,
  settleTerminalHolding,
} from "./terminalInvalidation";

export type RunStatusApplyResult = "applied" | "unknown_run" | "not_run_fact";

export function applyRunStatusFact(fact: StatusFact | null): RunStatusApplyResult {
  if (fact?.family !== "agent_run" && fact?.family !== "agent_run_activity") {
    return "not_run_fact";
  }
  if (fact.family === "agent_run_activity") {
    // A chat run's activity is the watcher's "active outside Ticketry" mark,
    // usually on an ended run the holding does not keep. The Conversations
    // list is the authority for ended chats, so it is read again instead of
    // resyncing over a run the holding never had. A ticket chat the holding
    // does keep takes the mark and its reopening (closed_at cleared) as is.
    if (isChatHostedRun(fact.run)) {
      applyAgentRunActivity(fact.run);
      writeAgentRunHostFacts(fact.run.agent_run_id, {
        outside_activity_at: fact.run.outside_activity_at ?? null,
        closed_at: fact.run.closed_at ?? null,
      });
      void refreshTerminalHoldings();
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
  if (fact.terminalOutcome && !fact.run?.board_location?.remote) {
    settleTerminalHolding(fact.agentRunId);
  }
  return "applied";
}

export function applyRunStatusFrame(frame: RunStatusEventFrame): RunStatusApplyResult {
  return applyRunStatusFact(readStatusFact(frame));
}
