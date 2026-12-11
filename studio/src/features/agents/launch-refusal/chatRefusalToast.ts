import { isTauri } from "@tauri-apps/api/core";
import { apiErrorMessage } from "../../../shared/api/errors";
import { toast, type ToastAction } from "../../../state/clientStore";
import { chatAvailable, currentChatHostStatus } from "../../agent-chat";
import { chatServerStore } from "../../agent-chat/server-mode/chatServerStore";
import { endAgentRun } from "../actions/agentRunActions";
import { CHAT_RUN_HOST } from "../status";
import { launchFailureMessage, type ChosenRunHost } from "../terminal";
import { cachedInstantLaunchSettings } from "../../settings/instant/instantLaunchSettingQuery";
import { chatRefusalFor, launchRefusalCode, type ChatRefusal } from "./chatRefusal";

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
 * Whether a launch sent with `host` ran on the chat host: the person's
 * choice, else the stored default Rust resolves (D-9). With no chat host
 * offered (browser, a build without chat, the host Off) Rust runs every
 * launch on the terminal whatever the default says, as the host menu's
 * `runHostOverrideFor` does.
 */
export function launchedOnChat(host: ChosenRunHost | undefined): boolean {
  if (host !== undefined) return host === CHAT_RUN_HOST;
  if (!isTauri() || !chatAvailable()) return false;
  if (!chatServerStore.getState().answer?.environments && currentChatHostStatus().state === "off") return false;
  return cachedInstantLaunchSettings()?.defaultHost === CHAT_RUN_HOST;
}

/** An interactive launch refusal offers actions for the requested run. */
export function toastLaunchRefusal(
  lead: string,
  error: unknown,
  handlers: ChatRefusalHandlers,
  { host, chatEnvironmentId }: { host?: ChosenRunHost; chatEnvironmentId?: string } = {},
): void {
  const code = launchRefusalCode(error);
  const refusal = chatRefusalFor(code, {
    chatRun: launchedOnChat(host),
    chatEnvironmentId,
  });
  if (!refusal) {
    toast.error(`${lead}: ${launchFailureMessage(error)}`);
    return;
  }
  toast.error(`${lead}: ${refusal.message}`, chatRefusalToastActions(refusal, handlers));
}
