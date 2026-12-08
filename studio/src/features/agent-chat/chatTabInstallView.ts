import type { ChatHostInstallStatus } from "../../runtime/chatHostInstallPayload";
import type { ChatHostInstallCommand } from "./chatHostInstall";
import { CHECKING_SENTENCE, installCopyFor, type InstallProgressView } from "./chatHostInstallCopy";

/**
 * What a hosted chat's body (and the Phone panel's host block) shows while
 * the chat host is not installed and usable (D-43, D-51): checking, the
 * progress note with its bar while working, otherwise the panel's sentence
 * and its main action. Never host copy, never an environment variable.
 */
export interface ChatTabInstallView {
  readonly message: string;
  readonly icon: "error" | "warning" | null;
  readonly progress: InstallProgressView | null;
  /** The stable prefix of `message` a live region reads (see InstallCopy.live). */
  readonly live: string | null;
  readonly command: { readonly command: ChatHostInstallCommand; readonly label: string } | null;
}

export const CHAT_HOST_NOT_INSTALLED = "Chat host is not installed.";

function freshInstall(status: ChatHostInstallStatus): boolean {
  return status.state === "notInstalled" && !status.complete && status.partialBytes === 0;
}

export function chatTabInstallView(status: ChatHostInstallStatus): ChatTabInstallView {
  if (status.state === "checking") {
    return { message: CHECKING_SENTENCE, icon: null, progress: null, live: null, command: null };
  }
  const copy = installCopyFor(status);
  if (copy.working) {
    return { message: copy.note, icon: null, progress: copy.progress, live: copy.live, command: null };
  }
  const main = copy.actions[0] ?? null;
  return {
    message: freshInstall(status) ? `${CHAT_HOST_NOT_INSTALLED} ${copy.sentence}` : copy.sentence,
    icon: copy.tone === "neutral" ? null : copy.tone,
    progress: null,
    live: null,
    command: main ? { command: main.command, label: main.label } : null,
  };
}
