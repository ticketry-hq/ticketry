import { usePhoneData, type PhoneRun } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { usePhoneShell } from "../parts/phoneShellContext";
import { atSubject, isOverByFailure, subjectName, type RunSubject } from "../parts/runSubject";
import { useStoppedHere } from "../parts/stoppedRuns";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function StopSheet({ run, subject }: { run: PhoneRun; subject: RunSubject }) {
  const { actions } = usePhoneData();
  const { locked, closeSheet, say } = usePhoneShell();
  const [, markStopped] = useStoppedHere(run.id);
  const action = useSheetAction();
  // It has stopped already; ending it only takes it off the board.
  const failed = isOverByFailure(subject, run);
  const stop = () =>
    void action.run(subjectName(subject), actions.stop({ runId: run.id }), (_, stillOpen) => {
      markStopped(true);
      if (stillOpen) closeSheet();
      say(failed ? "Agent cleared" : "Agent stopped");
    });
  const question = `${failed ? "Clear" : "Stop"} ${agentName(run.agent)} ${atSubject(subject)}?`;
  return (
    <Sheet label={question}>
      <h2 className="sheet-title">{question}</h2>
      {action.problem ? (
        <p className="problem" role="alert">{action.problem}</p>
      ) : (
        <p className="p">Files it already changed stay as they are.</p>
      )}
      <button type="button" className="btn stop" disabled={locked || action.busy} onClick={stop}>
        {failed ? (action.busy ? "Clearing…" : "Clear") : action.busy ? "Stopping…" : "Stop agent"}
      </button>
      <button type="button" className="btn sec" onClick={closeSheet}>
        {action.busy ? "Close" : failed ? "Keep it" : "Keep running"}
      </button>
    </Sheet>
  );
}
