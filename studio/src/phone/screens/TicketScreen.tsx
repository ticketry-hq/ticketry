import { usePhoneData, type PhoneTicket } from "../data/phoneData";
import { isFinished } from "../parts/boardSelectors";
import { BackIcon, FoldIcon } from "../parts/icons";
import { Markdown } from "../parts/markdown";
import { usePhoneShell } from "../parts/phoneShellContext";
import { readableColor } from "../parts/readableColor";
import { Screen } from "../parts/Screen";
import { TicketKey, TicketRow } from "../parts/TicketRow";
import { ToastPlace } from "../parts/toast";

export function TicketScreen({ ticketId }: { ticketId: string }) {
  const { board, back } = usePhoneShell();
  const ticket = board.ticketById.get(ticketId);
  const module = ticket?.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  return (
    <>
      <header className="head">
        <button type="button" className="icon" aria-label="Back" onClick={back}>
          <BackIcon />
        </button>
        <div className="title where">
          {ticket && <TicketKey ticket={ticket} />}
          {module && <span className="mut">{module.name}</span>}
        </div>
      </header>
      {ticket ? (
        <TicketBody ticket={ticket} />
      ) : (
        <Screen place={`ticket:${ticketId}`}>
          <p className="p">This ticket is no longer on the board.</p>
        </Screen>
      )}
    </>
  );
}

function TicketBody({ ticket }: { ticket: PhoneTicket }) {
  const data = usePhoneData();
  const { board } = usePhoneShell();
  const detail = data.useTicketDetail(ticket.id);
  const subTickets = board.childrenOf.get(ticket.id) ?? [];
  const parent = ticket.parentId ? board.ticketById.get(ticket.parentId) : undefined;
  return (
    <>
      <Screen place={`ticket:${ticket.id}`} ready={detail.status !== "loading"}>
        <h1 className="name">{ticket.name}</h1>
        {detail.status === "loading" && <p className="p mut">Loading…</p>}
        {detail.status === "failed" && (
          <p className="p">
            The description did not load. {detail.message}{" "}
            <button type="button" className="inline" onClick={data.retry}>
              Try again
            </button>
          </p>
        )}
        {detail.status === "ready" &&
          (detail.value.description.trim() ? (
            <Markdown text={detail.value.description} />
          ) : (
            <p className="p mut">No details yet.</p>
          ))}
        {subTickets.length > 0 && (
          <section aria-label="Sub-tickets">
            <div className="h">
              <span>Sub-tickets</span>
              <span className="mut">
                {subTickets.filter((child) => isFinished(board, child)).length} of{" "}
                {subTickets.length} done
              </span>
            </div>
            {subTickets.map((child) => (
              <TicketRow key={child.id} ticket={child} />
            ))}
          </section>
        )}
        {parent && <PartOf parent={parent} />}
      </Screen>
      <ToastPlace at="dock" />
      <TicketDock ticket={ticket} />
    </>
  );
}

function PartOf({ parent }: { parent: PhoneTicket }) {
  const { open } = usePhoneShell();
  return (
    <section aria-label="Part of">
      <div className="h">Part of</div>
      <div className="item">
        <button
          type="button"
          className="main"
          onClick={() => open({ screen: "ticket", ticketId: parent.id })}
        >
          <b>{parent.name}</b>
          <small>
            <TicketKey ticket={parent} />
          </small>
        </button>
        <span className="mut chevron">
          <FoldIcon />
        </span>
      </div>
    </section>
  );
}

function TicketDock({ ticket }: { ticket: PhoneTicket }) {
  const { board, locked, open, showSheet } = usePhoneShell();
  const state = board.stateById.get(ticket.stateId);
  return (
    <footer className="dock two">
      <button
        type="button"
        className="btn sec"
        disabled={locked}
        aria-label={`Move from ${state?.name ?? "its state"}`}
        onClick={() => showSheet({ kind: "move", ticketId: ticket.id })}
      >
        <span aria-hidden="true" style={{ color: readableColor(state?.color ?? "") }}>
          ■
        </span>{" "}
        {state?.name ?? "No state"}
      </button>
      {board.runByTicket.has(ticket.id) ? (
        <button
          type="button"
          className="btn"
          onClick={() => open({ screen: "agent", ticketId: ticket.id })}
        >
          Open agent
        </button>
      ) : (
        <button
          type="button"
          className="btn"
          disabled={locked}
          onClick={() => showSheet({ kind: "start", ticketId: ticket.id })}
        >
          Start…
        </button>
      )}
    </footer>
  );
}
