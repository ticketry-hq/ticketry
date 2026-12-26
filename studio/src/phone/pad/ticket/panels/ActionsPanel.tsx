import type { PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import type { OrderPlace } from "../../data/ticket/ticketData";
import { ticketOrder } from "../ticketOrder";
import type { TicketPanel } from "../ticketPanels";

/** What is done with a ticket now and then: its type, parent and place in the list, and deleting it. */
export function ActionsPanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, locked, showSheet } = usePhoneShell();
  const { busy, problem, run, goOn } = useSheetAction();
  const types = data.useTicketTypes();
  const order = ticketOrder(board, ticket);
  const parent = ticket.parentId ? board.ticketById.get(ticket.parentId) : undefined;
  const module = ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  const hasChildren = !!board.childrenOf.get(ticket.id)?.length;
  const list = parent?.moduleId === ticket.moduleId && parent
    ? `under ${parent.key}`
    : `in ${board.stateById.get(ticket.stateId)?.name ?? "its state"}`;

  const open = (name: "type" | "parent" | "delete") =>
    showSheet({ kind: "panel", panel: { part: "ticket", name, ticketId: ticket.id } satisfies TicketPanel });
  // The sheet stays: moving up is often done more than once.
  const move = (place: OrderPlace) =>
    void run(ticket.key, data.reorder({ ticketId: ticket.id, place }), goOn);

  return (
    <Sheet label={`Actions for ${ticket.key}`}>
      <h2 className="sheet-title">{ticket.key}</h2>
      {problem && <p className="problem" role="alert">{problem}</p>}
      <button type="button" className="row" disabled={locked} onClick={() => open("type")}>
        <span className="grow">Change type…</span>
        <small className="mut">{types.find(({ id }) => id === ticket.typeId)?.name}</small>
      </button>
      <button type="button" className="row" disabled={locked} onClick={() => open("parent")}>
        <span className="grow">Change parent…</span>
        <small className="mut">{parent ? parent.key : module?.name}</small>
      </button>
      <section aria-label="Order">
        <p className="order-now" role="status">
          {order.at > 0 ? `Number ${order.at} of ${order.count} ${list}` : "Not in a list"}
        </p>
        <div className="order-moves">
          <OrderButton name="Move to top" place={order.top} {...{ busy, locked, move }} />
          <OrderButton name="Move up" place={order.up} {...{ busy, locked, move }} />
          <OrderButton name="Move down" place={order.down} {...{ busy, locked, move }} />
        </div>
      </section>
      <button
        type="button"
        className="row danger"
        disabled={locked || hasChildren}
        onClick={() => open("delete")}
      >
        <span className="grow">
          Delete…
          {hasChildren && <small>It has sub-tickets. Delete or move those first.</small>}
        </span>
      </button>
    </Sheet>
  );
}

function OrderButton({
  name,
  place,
  busy,
  locked,
  move,
}: {
  name: string;
  place: OrderPlace | null;
  busy: boolean;
  locked: boolean;
  move: (place: OrderPlace) => void;
}) {
  // Not `disabled` while busy: that would throw focus away between two presses.
  return (
    <button
      type="button"
      className="tool"
      aria-disabled={busy || undefined}
      disabled={locked || !place}
      onClick={() => place && !busy && move(place)}
    >
      {name}
    </button>
  );
}
