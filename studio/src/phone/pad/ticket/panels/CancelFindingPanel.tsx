import { useRef } from "react";

import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import type { TicketPanel } from "../ticketPanels";

export function CancelFindingPanel({ panel }: { panel: Extract<TicketPanel, { name: "cancel-finding" }> }) {
  const data = usePadData().ticket;
  const { locked, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const keep = useRef<HTMLButtonElement>(null);
  const { findingId, findingKey } = panel;
  const cancel = () =>
    void run(findingKey, data.cancelFinding({ findingId }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      say(`${findingKey} is cancelled`);
    });
  return (
    <Sheet label={`Cancel ${findingKey}?`} focusFirst={keep}>
      <h2 className="sheet-title">Cancel {findingKey}?</h2>
      <p className="p">No agent will fix it. It stays listed as cancelled, and an agent on it is stopped.</p>
      {problem && <p className="problem" role="alert">{problem}</p>}
      <button type="button" className="btn stop" disabled={busy || locked} onClick={cancel}>
        {busy ? "Cancelling…" : problem ? "Try again" : "Cancel this finding"}
      </button>
      <button ref={keep} type="button" className="btn sec" onClick={closeSheet}>
        {busy ? "Close" : "Keep it"}
      </button>
    </Sheet>
  );
}
