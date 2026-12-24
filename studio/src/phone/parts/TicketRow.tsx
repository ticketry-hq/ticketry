import type { PhoneRun, PhoneTicket } from "../data/phoneData";
import { isFinished, isWaiting, openBlockers, RUN_WORDS } from "./boardSelectors";
import { isPendingRun } from "./pendingStarts";
import { usePhoneShell } from "./phoneShellContext";
import { readableColor } from "./readableColor";
import { Since } from "./relativeTime";

export function RunChip({ run }: { run: PhoneRun }) {
  return <span className={`chip ${run.label}`}>{RUN_WORDS[run.label]}</span>;
}

/** A ticket's number in its state's colour. */
export function TicketKey({ ticket }: { ticket: PhoneTicket }) {
  const { board } = usePhoneShell();
  const color = board.stateById.get(ticket.stateId)?.color ?? "";
  return (
    <span className="mono" style={{ color: readableColor(color) }}>
      {ticket.key}
    </span>
  );
}

function StartButton({ ticket }: { ticket: PhoneTicket }) {
  const shell = usePhoneShell();
  return (
    <button
      type="button"
      className="play"
      aria-label={`Start ${ticket.key}`}
      disabled={shell.locked}
      onClick={() => shell.showSheet({ kind: "start", ticketId: ticket.id })}
    >
      <i />
    </button>
  );
}

/**
 * One ticket in any list. One rule everywhere: a live ticket opens its agent,
 * an idle one opens its details.
 */
export function TicketRow({
  ticket,
  showModule = false,
  inNow = false,
}: {
  ticket: PhoneTicket;
  showModule?: boolean;
  inNow?: boolean;
}) {
  const shell = usePhoneShell();
  const { board } = shell;
  const run = board.runByTicket.get(ticket.id);
  const module = ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  const subTickets = board.childrenOf.get(ticket.id)?.length ?? 0;
  const blockers = openBlockers(board, ticket);
  const highlighted = inNow && run && isWaiting(run);
  return (
    <div className={highlighted ? "item wait" : "item"}>
      <button
        type="button"
        className="main"
        onClick={() => shell.open({ screen: run ? "agent" : "ticket", ticketId: ticket.id })}
      >
        <b>{ticket.name}</b>
        <small>
          <TicketKey ticket={ticket} />
          {showModule && module && ` · ${module.name}`}
          {run && !isPendingRun(run) && run.label !== "starting" && (
            <>
              {" · "}
              <Since at={run.since} />
            </>
          )}
          {run?.otherMac && ` · on ${run.otherMac}`}
          {!inNow && subTickets > 0 && ` · ${subTickets} sub-ticket${subTickets === 1 ? "" : "s"}`}
          {blockers.length > 0 &&
            ` · after ${blockers[0].key}${blockers.length > 1 ? ` +${blockers.length - 1}` : ""}`}
        </small>
      </button>
      {run ? <RunChip run={run} /> : !isFinished(board, ticket) && <StartButton ticket={ticket} />}
    </div>
  );
}
