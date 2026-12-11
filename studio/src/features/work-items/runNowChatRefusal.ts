import {
  chatRefusalFor,
  chatRefusalToastActions,
  launchedOnChat,
  toastLaunchRefusal,
} from "../agents/launch-refusal";
import { launchDefaultAgent, type ChosenRunHost } from "../agents/terminal";
import { toast } from "../../state/clientStore";
import type { WorkItem } from "../../shared/api/types";
import { RunNowRefusalError } from "./internal/runNowTransport";

/** Run now again from Ideas, after a refusal that did not move the Story. */
export interface RunNowAgain {
  /** The host the person chose for this Run now, if any; Retry keeps it. */
  readonly host?: ChosenRunHost;
  readonly chatEnvironmentId?: string;
  readonly retry: () => void;
  readonly runAgainInTerminal: () => void;
}

/**
 * A plain Run item on the item Run now already moved: Run now cannot be sent
 * again, because the Story has left Ideas.
 */
async function runMovedItem(
  item: WorkItem,
  moduleId: string | null,
  host?: ChosenRunHost,
  chatEnvironmentId?: string,
): Promise<void> {
  try {
    await launchDefaultAgent(
      item.id,
      moduleId ? { projectId: item.project_id, moduleId } : undefined,
      host,
      ...(chatEnvironmentId ? [chatEnvironmentId] : []),
    );
    toast.success("Agent run started.");
  } catch (error) {
    toastLaunchRefusal("Agent run could not be started", error, {
      retry: () => void runMovedItem(item, moduleId, host, chatEnvironmentId),
      runInTerminal: () => void runMovedItem(item, moduleId, "terminal"),
    }, { host, chatEnvironmentId });
  }
}

/**
 * The toast for a Run now that a chat refusal stopped (D-10, D-31); false for
 * any other refusal. Refused before moving, its ways out send Run now again.
 * Moved but not started, it is a warning that says where the item now is,
 * and its ways out run the moved item as a plain Run item.
 */
export function toastRunNowLaunchRefusal(
  error: unknown,
  item: WorkItem,
  moduleId: string | null,
  again: RunNowAgain,
): boolean {
  if (!(error instanceof RunNowRefusalError)) return false;
  const { code, committed_state: moved } = error.body;
  const refusal = chatRefusalFor(code, {
    chatRun: launchedOnChat(again.host),
    chatEnvironmentId: again.chatEnvironmentId,
  });
  if (!refusal) return false;
  if (!moved) {
    toast.error(
      `Run now could not be started: ${refusal.message}`,
      chatRefusalToastActions(refusal, {
        retry: again.retry,
        runInTerminal: again.runAgainInTerminal,
      }),
    );
    return true;
  }
  toast.warning(
    `Moved to ${moved.name}, but the agent did not start: ${refusal.message}`,
    chatRefusalToastActions(refusal, {
      retry: () => void runMovedItem(item, moduleId, again.host, again.chatEnvironmentId),
      runInTerminal: () => void runMovedItem(item, moduleId, "terminal"),
    }),
  );
  return true;
}
