import type { PhoneTicket } from "../../../data/phoneData";
import { agentName } from "../../../parts/agentName";
import { isFinished } from "../../../parts/boardSelectors";
import { isPendingRun } from "../../../parts/pendingStarts";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Since } from "../../../parts/relativeTime";
import { RunChip } from "../../../parts/TicketRow";
import { usePadShell } from "../../shell/padShellContext";
import { useTicketChats } from "../ticketChats";

/** The agents on the ticket now, and the way to start one, or one more. */
export function StartBox({ ticket }: { ticket: PhoneTicket }) {
  const { board, locked, showSheet } = usePhoneShell();
  const { showTab } = usePadShell();
  const { tabs, shown } = useTicketChats(ticket);
  if (!tabs.length && isFinished(board, ticket)) return null;
  const starting = !!shown && isPendingRun(shown);
  return (
    <section aria-label="Agents" className="start-box">
      {tabs.map(({ run, name, place }) => (
        <button key={run.id} type="button" className="agent-row" onClick={() => showTab(place)}>
          <span className="grow">
            <b>{name === "Chat" ? agentName(run.agent) : name}</b>
            <small>
              {isPendingRun(run) || run.label === "starting" ? "Starting" : <Since at={run.since} />}
              {run.otherMac ? ` · on ${run.otherMac}` : !run.chat && " · in a terminal"}
            </small>
          </span>
          <RunChip run={run} />
        </button>
      ))}
      {!isFinished(board, ticket) && (
        <button
          type="button"
          className={tabs.length ? "tool" : "tool primary"}
          disabled={locked || starting}
          onClick={() => showSheet({ kind: "start", ticketId: ticket.id })}
        >
          {tabs.length ? "Start another chat…" : "Start…"}
        </button>
      )}
    </section>
  );
}
