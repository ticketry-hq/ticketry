import { usePhoneData, type PhoneTicket } from "../../../data/phoneData";
import { isWaiting } from "../../../parts/boardSelectors";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { readableColor } from "../../../parts/readableColor";
import { TicketColumnRow } from "../../shell/ColumnRow";

/** What the ticket is broken down into: open one, move it on, add one, or run them in turn. */
export function SubTicketsSection({ ticket }: { ticket: PhoneTicket }) {
  const { board, locked, showSheet } = usePhoneShell();
  const { group, blocked } = usePhoneData().startOptions(ticket.id);
  const children = board.childrenOf.get(ticket.id) ?? [];
  const canRun = group && !blocked && !board.runByTicket.has(ticket.id);
  return (
    <section aria-label="Sub-tickets">
      <div className="section-head">
        <h2 className="h">Sub-tickets</h2>
        <button
          type="button"
          className="inline"
          aria-label="Add a sub-ticket"
          disabled={locked}
          onClick={() =>
            showSheet({ kind: "panel", panel: { part: "ticket", name: "sub-ticket", ticketId: ticket.id } })}
        >
          Add…
        </button>
      </div>
      {!children.length && <p className="p mut">None yet.</p>}
      {children.map((child) => {
        const run = board.runByTicket.get(child.id);
        return (
          <div key={child.id} className={run && isWaiting(run) ? "linked-row wait" : "linked-row"}>
            <TicketColumnRow ticket={child} isLink />
            <button
              type="button"
              className="tool state"
              disabled={locked}
              aria-haspopup="dialog"
              aria-label={`Move ${child.key} from ${board.stateById.get(child.stateId)?.name ?? "its state"}`}
              onClick={() => showSheet({ kind: "move", ticketId: child.id })}
            >
              <i style={{ background: readableColor(board.stateById.get(child.stateId)?.color ?? "") }} />
              {board.stateById.get(child.stateId)?.name ?? "No state"}
            </button>
          </div>
        );
      })}
      {canRun && (
        <button
          type="button"
          className="tool run-group"
          disabled={locked}
          onClick={() => showSheet({
            kind: "panel", panel: { part: "ticket", name: "start", ticketId: ticket.id, mode: "group" },
          })}
        >
          {group.count === 1 ? "Run the open one…" : `Run ${group.count} one at a time…`}
        </button>
      )}
    </section>
  );
}
