import { useRef } from "react";

import type { PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import { descriptionDraftKey, titleDraftKey } from "../draftKeys";
import { usePadShell } from "../../shell/padShellContext";

/** Deleting cannot be undone, so Cancel has the focus. */
export function DeletePanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, locked, closeSheet, leave, say, unsent } = usePhoneShell();
  const { place } = usePadShell();
  const { busy, problem, run } = useSheetAction();
  const cancel = useRef<HTMLButtonElement>(null);
  const agent = board.runByTicket.get(ticket.id);

  const remove = () =>
    void run(ticket.key, data.remove({ ticketId: ticket.id }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      unsent.update(({ edits }) => ({
        edits: Object.fromEntries(Object.entries(edits).filter(([key]) =>
          key !== descriptionDraftKey(ticket.id) && key !== titleDraftKey(ticket.id))),
      }));
      leave(place);
      say(`${ticket.key} is deleted`);
    });

  return (
    <Sheet label={`Delete ${ticket.key}?`} focusFirst={cancel}>
      <h2 className="sheet-title">Delete {ticket.key}?</h2>
      <p className="p">{ticket.name}</p>
      <p className="p">
        This cannot be undone.{agent && " An agent is still on it."}
      </p>
      {problem && <p className="problem" role="alert">{problem}</p>}
      <button type="button" className="btn stop" disabled={busy || locked} onClick={remove}>
        {busy ? "Deleting…" : problem ? "Try again" : "Delete"}
      </button>
      <button ref={cancel} type="button" className="btn sec" onClick={closeSheet}>
        {busy ? "Close" : "Cancel"}
      </button>
    </Sheet>
  );
}
