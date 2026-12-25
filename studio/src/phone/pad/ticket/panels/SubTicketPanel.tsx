import { useRef } from "react";

import type { PhoneBoard, PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import type { TicketType } from "../../data/ticket/ticketData";
import { useTextDraft } from "../../editor/useTextDraft";
import { usePanelState } from "../../usePanelState";

/** Like the ones already there; else what a Story is built from; else the ticket's own type. */
function usualType(board: PhoneBoard, ticket: PhoneTicket, types: readonly TicketType[]): string {
  return board.childrenOf.get(ticket.id)?.at(-1)?.typeId
    ?? types.find(({ name }) => name === "Implementation")?.id
    ?? ticket.typeId;
}

export function SubTicketPanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, locked, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const types = data.useTicketTypes();
  const [chosenType, setType] = usePanelState<string | null>("sub-ticket-type", null);
  const typeId = chosenType ?? usualType(board, ticket, types);
  const [draft, setDraft, settle] = useTextDraft(`sub-ticket:${ticket.id}`);
  const text = draft?.text ?? "";
  const name = text.trim();
  const field = useRef<HTMLInputElement>(null);

  const add = () => {
    if (!name || busy || locked) return;
    void run("Sub-ticket", data.addSubTicket({ parentId: ticket.id, typeId, name }), (_, stillOpen) => {
      settle({ sent: text });
      if (stillOpen) closeSheet();
      say("Sub-ticket added");
    });
  };

  return (
    <Sheet label={`New sub-ticket of ${ticket.key}`} focusFirst={field}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          add();
        }}
      >
        <h2 className="sheet-title">New sub-ticket of {ticket.key}</h2>
        <input
          ref={field}
          type="text"
          aria-label="Name of the sub-ticket"
          placeholder="What has to be done?"
          autoComplete="off"
          enterKeyHint="done"
          readOnly={busy}
          value={text}
          onChange={(event) =>
            setDraft(event.target.value
              ? { text: event.target.value, startedFrom: "", version: null }
              : null)}
        />
        {types.length > 1 && (
          <label className="pick">
            <span>Type</span>
            <select value={typeId} disabled={busy} onChange={(event) => setType(event.target.value)}>
              {types.map((type) => <option key={type.id} value={type.id}>{type.name}</option>)}
            </select>
          </label>
        )}
        {problem && <p className="problem" role="alert">{problem}</p>}
        <button type="submit" className="btn" disabled={busy || locked || !name}>
          {busy ? "Adding…" : problem ? "Try again" : "Add"}
        </button>
      </form>
    </Sheet>
  );
}
