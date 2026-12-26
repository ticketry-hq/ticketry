import { useCallback } from "react";

import { useAgentStatusSelection } from "../../features/agents/status/hooks";
import type { AgentStatusData } from "../../features/agents/status/types";
import { runsOfTicket } from "./board/runChoice";
import type { PhoneRun } from "./phoneData";

/** What only an output tick changed draws the same. */
const same = (left: readonly PhoneRun[], right: readonly PhoneRun[]) =>
  JSON.stringify(left) === JSON.stringify(right);

/** Every live run of the requested tickets, from the live status stream. */
export function useTicketRuns(tickets: string | readonly string[]): readonly PhoneRun[] {
  const select = useCallback(
    (holding: AgentStatusData) => runsOfTicket(holding.runs, tickets),
    [tickets],
  );
  return useAgentStatusSelection(select, same);
}
