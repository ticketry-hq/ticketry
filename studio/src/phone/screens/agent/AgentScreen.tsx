import { useEffect } from "react";

import type { PhoneRun, PhoneTicket } from "../../data/phoneData";
import { useRemembered } from "../../navigation/screenMemory";
import { BackIcon } from "../../parts/icons";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { useStoppedHere } from "../../parts/stoppedRuns";
import { ToastPlace } from "../../parts/toast";
import { AgentChat, ENDED_HERE, ENDED_THERE } from "./AgentChat";
import { AgentHeader } from "./AgentHeader";

/**
 * One ticket's agent. Which parts it has depends on where the run lives: a
 * chat on this Mac is read and answered here, a terminal can only be stopped,
 * and a run on another Mac can only be looked at.
 */
export function AgentScreen({ ticketId }: { ticketId: string }) {
  const { board, back } = usePhoneShell();
  const ticket = board.ticketById.get(ticketId);
  if (ticket) return <TicketAgent ticket={ticket} />;
  return (
    <>
      <header className="head">
        <button type="button" className="icon" aria-label="Back" onClick={back}>
          <BackIcon />
        </button>
      </header>
      <Message text="This ticket is no longer on the board." />
    </>
  );
}

function TicketAgent({ ticket }: { ticket: PhoneTicket }) {
  const { board } = usePhoneShell();
  const live = board.runByTicket.get(ticket.id) ?? null;
  const last = useLastRun(ticket.id, live);
  const run = live ?? last;
  const [stoppedHere] = useStoppedHere(run?.id ?? null);
  const status = stoppedHere ? "stopped" : live ? "live" : "ended";
  const onThisMac = !!run && !run.otherMac;
  const failed = status === "live" && run?.label === "failed";
  return (
    <>
      <AgentHeader
        ticket={ticket}
        run={run}
        status={status}
        stoppable={status === "live" && onThisMac && (!failed || run.chat) && !isPendingRun(run)}
      />
      <ToastPlace at="top" />
      {onThisMac && run.chat ? (
        <AgentChat ticket={ticket} run={run} status={status} />
      ) : (
        <>
          <Message text={statusOnly(run, status)} />
          <StatusDock ticket={ticket} run={run} over={status !== "live" || failed} />
        </>
      )}
    </>
  );
}

/** Ended runs leave the board; the one just read should not vanish from under the reader. */
function useLastRun(ticketId: string, live: PhoneRun | null): PhoneRun | null {
  const [last, setLast] = useRemembered<PhoneRun | null>(`last-run:${ticketId}`, null);
  useEffect(() => {
    if (live && !isPendingRun(live) && live.id !== last?.id) setLast(live);
  }, [live, last, setLast]);
  return last;
}

function statusOnly(run: PhoneRun | null, status: "live" | "stopped" | "ended"): string {
  if (!run) return "No agent is running on this ticket.";
  if (status === "stopped") return ENDED_HERE;
  if (status === "ended") return ENDED_THERE;
  if (run.otherMac) return `Runs on ${run.otherMac}. Open it there.`;
  return "This agent runs in a terminal. Open it in Ticketry on your Mac to read or reply.";
}

function StatusDock({
  ticket,
  run,
  over,
}: {
  ticket: PhoneTicket;
  run: PhoneRun | null;
  over: boolean;
}) {
  const { locked, showSheet } = usePhoneShell();
  if (run?.otherMac) return null;
  return (
    <footer className="dock">
      {over || !run ? (
        <button
          type="button"
          className="btn"
          disabled={locked}
          onClick={() => showSheet({ kind: "start", ticketId: ticket.id })}
        >
          {run ? "Start again…" : "Start…"}
        </button>
      ) : (
        <button
          type="button"
          className="btn sec danger"
          disabled={locked}
          onClick={() => showSheet({ kind: "stop", run })}
        >
          Stop agent…
        </button>
      )}
    </footer>
  );
}

function Message({ text }: { text: string }) {
  return (
    <main className="screen out" tabIndex={-1}>
      <p className="centered">{text}</p>
    </main>
  );
}
