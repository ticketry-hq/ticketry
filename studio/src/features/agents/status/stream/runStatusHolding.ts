import type { RunStatusEventFrame } from "../types";
import { isChatHostedRun } from "../holdingRunHost";
import { writeRunFact, type RunStatusApplyResult } from "./runFactHolding";
import { readStatusFact, type StatusFact } from "./statusFacts";
import {
  refreshTerminalHoldings,
  settleTerminalHolding,
} from "./terminalInvalidation";

export type { RunStatusApplyResult } from "./runFactHolding";

export function applyRunStatusFact(fact: StatusFact | null): RunStatusApplyResult {
  const result = writeRunFact(fact);
  if (fact?.family === "agent_run_activity" && (fact.renamed || isChatHostedRun(fact.run))) {
    // The Conversations list is the authority for titles and for ended chats,
    // so it is read again instead of resyncing over a run the holding never had.
    void refreshTerminalHoldings();
  } else if (
    fact?.family === "agent_run" && result === "applied" &&
    fact.terminalOutcome && !fact.run?.board_location?.remote
  ) {
    settleTerminalHolding(fact.agentRunId);
  }
  return result;
}

export function applyRunStatusFrame(frame: RunStatusEventFrame): RunStatusApplyResult {
  return applyRunStatusFact(readStatusFact(frame));
}
