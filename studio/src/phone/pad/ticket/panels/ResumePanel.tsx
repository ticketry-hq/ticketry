import type { PhoneTicket } from "../../../data/phoneData";
import { useRemembered } from "../../../navigation/screenMemory";
import { agentName } from "../../../parts/agentName";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import { usePadShell } from "../../shell/padShellContext";

/** Takes up an agent that ran in a terminal, where it left off. */
export function ResumePanel({ ticket, runId, agent }: { ticket: PhoneTicket; runId: string; agent: string }) {
  const data = usePadData().ticket;
  const { locked, closeSheet, say } = usePhoneShell();
  const { showTab } = usePadShell();
  const { busy, problem, run } = useSheetAction();
  // Kept while the page lives: closing this sheet and trying again is the same ask.
  const [kept, keep] = useRemembered<string | null>(`resume:${runId}`, null);

  const resume = async () => {
    const requestId = kept ?? crypto.randomUUID();
    keep(requestId);
    const request = data.resume({ requestId, ticketId: ticket.id, runId });
    void request.then((result) => {
      if (result.ok || result.spent) keep(null);
    });
    await run(ticket.key, request, (resumed, stillOpen) => {
      if (stillOpen) {
        closeSheet();
        showTab({ screen: "agent", ticketId: ticket.id, runId: resumed.runId });
      }
      say(`${agentName(agent)} goes on`);
    });
  };

  const title = `Resume ${agentName(agent)} on ${ticket.key}?`;
  return (
    <Sheet label={title}>
      <h2 className="sheet-title">{title}</h2>
      <p className="p">
        It goes on in a terminal on your Mac, with what it already knows. Here you see its status and
        can stop it.
      </p>
      {problem && <p className="problem" role="alert">{problem}</p>}
      <button type="button" className="btn" disabled={busy || locked} onClick={() => void resume()}>
        {busy ? "Resuming…" : problem ? "Try again" : "Resume"}
      </button>
      <button type="button" className="btn sec" onClick={closeSheet}>
        {busy ? "Close" : "Cancel"}
      </button>
    </Sheet>
  );
}
