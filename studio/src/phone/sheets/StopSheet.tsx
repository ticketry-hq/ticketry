import { usePhoneData, type PhoneRun, type PhoneTicket } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { usePhoneShell } from "../parts/phoneShellContext";
import { useStoppedHere } from "../parts/stoppedRuns";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function StopSheet({ run, ticket }: { run: PhoneRun; ticket: PhoneTicket }) {
  const { actions } = usePhoneData();
  const { locked, closeSheet, say } = usePhoneShell();
  const [, markStopped] = useStoppedHere(run.id);
  const action = useSheetAction();
  // A failed one has stopped already; ending it only takes it off the board.
  const failed = run.label === "failed";
  const stop = () =>
    void action.run(ticket.key, actions.stop({ runId: run.id }), (_, stillOpen) => {
      markStopped(true);
      if (stillOpen) closeSheet();
      say(failed ? "Agent cleared" : "Agent stopped");
    });
  const question = `${failed ? "Clear" : "Stop"} ${agentName(run.agent)} on ${ticket.key}?`;
  return (
    <Sheet label={question}>
      <h2 className="sheet-title">{question}</h2>
      {action.problem ? (
        <p className="problem">{action.problem}</p>
      ) : (
        <p className="p">Files it already changed stay as they are.</p>
      )}
      <button type="button" className="btn stop" disabled={locked || action.busy} onClick={stop}>
        {failed ? (action.busy ? "Clearing…" : "Clear") : action.busy ? "Stopping…" : "Stop agent"}
      </button>
      <button type="button" className="btn sec" onClick={closeSheet}>
        {failed ? "Keep it" : "Keep running"}
      </button>
    </Sheet>
  );
}
