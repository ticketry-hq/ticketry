import { usePhoneData, type PhoneRun, type PhoneTicket } from "../../data/phoneData";
import type { Place } from "../../navigation/navigationStack";
import { agentName } from "../../parts/agentName";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";

export interface TicketChatTab {
  readonly run: PhoneRun;
  /** `Chat`, or its agent's name when there is more than one. */
  readonly name: string;
  readonly place: Place;
}

export interface TicketChats {
  /** Every live run of the ticket, the oldest first, and a start that is on its way. */
  readonly tabs: readonly TicketChatTab[];
  /** The one the board shows. */
  readonly shown: PhoneRun | null;
}

/** `Claude`, `Codex`, `Claude 2`. */
function names(runs: readonly PhoneRun[]): string[] {
  if (runs.length < 2) return runs.map(() => "Chat");
  const seen = new Map<string, number>();
  return runs.map(({ agent }) => {
    const count = (seen.get(agent) ?? 0) + 1;
    seen.set(agent, count);
    return count === 1 ? agentName(agent) : `${agentName(agent)} ${count}`;
  });
}

/**
 * The chats of one ticket as tabs. While there is one, its place does not name
 * it: the tab then goes on with whatever agent the ticket has next.
 */
export function useTicketChats(ticket: PhoneTicket): TicketChats {
  const { board } = usePhoneShell();
  const live = usePhoneData().useTicketRuns(ticket.id);
  const shown = board.runByTicket.get(ticket.id) ?? null;
  const runs = shown && !live.some(({ id }) => id === shown.id) ? [...live, shown] : live;
  const labels = names(runs);
  return {
    shown,
    tabs: runs.map((run, at) => ({
      run,
      name: labels[at]!,
      place: {
        screen: "agent",
        ticketId: ticket.id,
        // One still on its way has no id of its own yet, and is the one shown.
        ...(runs.length > 1 && !isPendingRun(run) && { runId: run.id }),
      },
    })),
  };
}

/** The run a chat place means, or null when that one is not live. */
export function runAt({ tabs, shown }: TicketChats, runId: string | null): PhoneRun | null {
  return runId ? tabs.find(({ run }) => run.id === runId)?.run ?? null : shown;
}
