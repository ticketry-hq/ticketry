import type { ChatHostState } from "../../../runtime";
import type { ChatHostInstallStatus } from "../../../runtime/chatHostInstallPayload";
import { installBlocksChat } from "../../agent-chat";
import type { ChosenRunHost } from "../terminal";

export const CHAT_HOST_STARTING_NOTE = "Chat host is starting…";
export const CHAT_HOST_DOWN_NOTE = "Chat host is not running";

/** Whether Run item and Run now offer the per-run host menu (S6, D-22). */
export type RunHostOverride =
  | { readonly offered: false }
  | {
      readonly offered: true;
      /** The stored default, marked '(default)'; null while loading or after a failed read. */
      readonly defaultHost: ChosenRunHost | null;
      /** Why 'Run in chat' cannot be chosen now; null when it can. */
      readonly chatNote: string | null;
    };

export interface RunHostOverrideSources {
  /** Browser development: no chat host is ever installed there. */
  readonly browser: boolean;
  /** Whether this build offers chat at all. */
  readonly chatBuild: boolean;
  readonly hostState: ChatHostState;
  /** The stored default, once read. */
  readonly defaultHost: string | undefined;
  /** Whether this desktop build has install commands (Phase 5). */
  readonly installRuntime: boolean;
  /** The chat host install status; null until read. */
  readonly install: ChatHostInstallStatus | null;
}

/**
 * No chat host to run on (Phase 5, D-46): the install is not installed or
 * external, or not read yet. The desktop publishes Off only for an external
 * host, so a missing managed host reads `unknown` and the install decides.
 */
export function chatHostMissing(sources: Pick<RunHostOverrideSources, "installRuntime" | "install">): boolean {
  return sources.installRuntime && (sources.install === null || installBlocksChat(sources.install));
}

const NOT_OFFERED: RunHostOverride = { offered: false };

function chatNoteFor(state: ChatHostState): string | null {
  // "unknown" is the host not yet heard from: Rust decides, as the composer does.
  if (state === "ready" || state === "unknown") return null;
  return state === "starting" ? CHAT_HOST_STARTING_NOTE : CHAT_HOST_DOWN_NOTE;
}

/**
 * The host menu is offered on desktop whenever a chat host is installed,
 * whether or not the stored default could be read: a failed read only drops
 * the '(default)' mark. With no chat host (Off, or not installed or not yet
 * read) every run is on the terminal, so there is nothing to choose.
 */
export function runHostOverrideFor(sources: RunHostOverrideSources): RunHostOverride {
  if (sources.browser || !sources.chatBuild || sources.hostState === "off" || chatHostMissing(sources)) {
    return NOT_OFFERED;
  }
  const defaultHost: ChosenRunHost | null = sources.defaultHost === undefined
    ? null
    : sources.defaultHost === "t3_thread" ? "t3_thread" : "terminal";
  return { offered: true, defaultHost, chatNote: chatNoteFor(sources.hostState) };
}
