import { usePhoneData, type PhoneConversation } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { usePhoneShell } from "../parts/phoneShellContext";
import { useConversationIsLive } from "../parts/stoppedRuns";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

/** Puts a chat away for good. Its screen has nothing left to show then, so the person goes back. */
export function CloseSheet({ conversation }: { conversation: PhoneConversation }) {
  const { actions } = usePhoneData();
  const { locked, leave, closeSheet, say } = usePhoneShell();
  const action = useSheetAction();
  const { id, title, run } = conversation;
  const stops = useConversationIsLive(conversation);
  const close = () =>
    void action.run(`Close “${title}”`, actions.closeConversation({ runId: id }), () => {
      leave({ screen: "conversation", runId: id });
      say("Chat closed");
    });
  return (
    <Sheet label={`Close “${title}”?`}>
      <h2 className="sheet-title">Close “{title}”?</h2>
      {action.problem ? (
        <p className="problem" role="alert">{action.problem}</p>
      ) : (
        <p className="p">
          {stops && `This stops ${agentName(run.agent)}. Files it already changed stay as they are. `}
          The chat leaves the list on your Mac too.
        </p>
      )}
      <button type="button" className="btn stop" disabled={locked || action.busy} onClick={close}>
        {action.busy ? "Closing…" : stops ? "Stop and close" : "Close chat"}
      </button>
      <button type="button" className="btn sec" onClick={closeSheet}>
        {/* "Close" would read as closing the chat. */}
        {action.busy ? "Hide this" : "Keep it"}
      </button>
    </Sheet>
  );
}
