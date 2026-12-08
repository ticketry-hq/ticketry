import { apiErrorMessage } from "../../../shared/api/errors";
import { toast, type ToastAction } from "../../../state/clientStore";
import { endAgentRun } from "../actions/agentRunActions";
import { CHAT_RUN_HOST } from "../status";
import { launchFailureMessage } from "../terminal";
import { chatRefusalFor, launchRefusalCode, type ChatRefusal } from "./chatRefusal";
import { liveChatRunOn } from "./liveChatIncumbent";

/** What each way out does for the launch that was refused. */
export interface ChatRefusalHandlers {
  /** The same launch again, on the same host. */
  readonly retry: () => void;
  /** The same work item, on the terminal. */
  readonly runInTerminal: () => void;
}

export const END_PREVIOUS_CHAT_RUN = "End previous chat run";
export const PREVIOUS_CHAT_RUN_ENDED = "Previous chat run ended. You can run the item now.";

/** Ends the live chat run the refusal named; ending needs no chat host. */
export async function endPreviousChatRun(runId: string): Promise<void> {
  try {
    await endAgentRun(runId, CHAT_RUN_HOST);
    toast.success(PREVIOUS_CHAT_RUN_ENDED);
  } catch (error) {
    toast.error(`The previous chat run was not ended: ${apiErrorMessage(error)}`);
  }
}

/** The toast buttons for a chat refusal, in the order it offers them. */
export function chatRefusalToastActions(
  refusal: ChatRefusal,
  handlers: ChatRefusalHandlers,
): ToastAction[] {
  return refusal.actions.map((action): ToastAction => {
    switch (action) {
      case "retry":
        return { label: "Retry", run: handlers.retry };
      case "run_in_terminal":
        return { label: "Run in terminal", run: handlers.runInTerminal };
      case "end_previous_run": {
        const runId = refusal.previousRunId!;
        return {
          label: END_PREVIOUS_CHAT_RUN,
          confirm: { label: "End chat" },
          run: () => void endPreviousChatRun(runId),
        };
      }
    }
  });
}

/**
 * The error toast for a refused launch on `issueId`: `<lead>: <reason>`. A
 * chat refusal brings its ways out; the bare `chat_host_unavailable` is read
 * as the live-incumbent refusal when the item has a live chat run.
 */
export function toastLaunchRefusal(
  lead: string,
  error: unknown,
  issueId: string,
  handlers: ChatRefusalHandlers,
): void {
  const code = launchRefusalCode(error);
  const refusal = chatRefusalFor(code, {
    liveChatRunId: code === "chat_host_unavailable" ? liveChatRunOn(issueId) : null,
  });
  if (!refusal) {
    toast.error(`${lead}: ${launchFailureMessage(error)}`);
    return;
  }
  toast.error(`${lead}: ${refusal.message}`, chatRefusalToastActions(refusal, handlers));
}
