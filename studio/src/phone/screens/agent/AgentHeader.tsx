import type { PhoneRun, PhoneTicket } from "../../data/phoneData";
import { agentName } from "../../parts/agentName";
import { BackIcon, MoreIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Since } from "../../parts/relativeTime";
import { RunChip, TicketKey } from "../../parts/TicketRow";

export function AgentHeader({
  ticket,
  run,
  status,
  stoppable,
}: {
  ticket: PhoneTicket;
  run: PhoneRun | null;
  /** `live` shows the run's own label; the others are ways it is over. */
  status: "live" | "stopped" | "ended";
  stoppable: boolean;
}) {
  const { back, open, showSheet } = usePhoneShell();
  return (
    <header className="head">
      <button type="button" className="icon" aria-label="Back" onClick={back}>
        <BackIcon />
      </button>
      <button
        type="button"
        className="title"
        onClick={() => open({ screen: "ticket", ticketId: ticket.id })}
      >
        <b>{ticket.name}</b>
        <small>
          <TicketKey ticket={ticket} />
          {run && (
            <>
              {" · "}
              <span className={`agent-name ${run.agent}`}>{agentName(run.agent)}</span>
              {" · "}
              {status === "live" ? (
                <>
                  <RunChip run={run} />
                  {run.label !== "starting" && (
                    <>
                      {" "}
                      <Since at={run.since} />
                    </>
                  )}
                </>
              ) : (
                <span>{status === "stopped" ? "Stopped" : "Ended"}</span>
              )}
            </>
          )}
        </small>
      </button>
      {run && stoppable && (
        <button
          type="button"
          className="icon"
          aria-label="More actions"
          onClick={() => showSheet({ kind: "more", run })}
        >
          <MoreIcon />
        </button>
      )}
    </header>
  );
}
