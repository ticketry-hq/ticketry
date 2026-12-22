import type { RunItemOutcome } from "../agents/terminal";
import { toast, useClientStore } from "../../state/clientStore";

/**
 * Tells the person what a Run press did (CDN-3634). A started run says so;
 * its tab opens when the run appears. A press the ticket's running chat took
 * shows that chat's tab and says whether the state's prompt was sent or the
 * chat already had it, since no new run will appear. Returns whether the
 * press went to the running chat.
 */
export function announceRunItemOutcome(taskId: string, outcome: RunItemOutcome): boolean {
  if (outcome.delivery === "started" || outcome.agentRunId === null) {
    toast.success("Agent run started.");
    return false;
  }
  useClientStore.getState().selectChatRun(taskId, outcome.agentRunId);
  if (outcome.delivery === "sent_to_chat") {
    toast.success("Sent this state's prompt to the running chat.");
  } else {
    toast.info(
      "Nothing sent: the running chat already has this state's prompt since the ticket last moved.",
    );
  }
  return true;
}
