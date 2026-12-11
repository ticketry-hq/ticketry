import type { ChatHostState } from "../../../runtime";
import type { ChatHostInstallStatus } from "../../../runtime/chatHostInstallPayload";
import { chatHostMissing } from "./runHostOverrideModel";

/** What the Run item's host chip shows. Rust decides the host; this reports it. */
export type RunHostChip =
  | { readonly kind: "hidden" }
  | { readonly kind: "loading" }
  | { readonly kind: "host"; readonly label: "Terminal" | "Chat" };

export interface RunHostChipSources {
  /** Browser development: the adapter's chat host decides, not `hostState`. */
  readonly browser: boolean;
  /**
   * Browser development: whether the adapter runs a chat host
   * (`TICKETRY_ADAPTER_CHAT_HOST=1`); null until it answers.
   */
  readonly browserChatHost: boolean | null;
  /** Whether this build offers chat at all. */
  readonly chatBuild: boolean;
  readonly hostState: ChatHostState;
  readonly hasDeviceState?: boolean;
  /** The stored default, once read. */
  readonly defaultHost: string | undefined;
  readonly loading: boolean;
  readonly failed: boolean;
  /** Whether this desktop build has install commands (Phase 5). */
  readonly installRuntime: boolean;
  /** The chat host install status; null until read. */
  readonly install: ChatHostInstallStatus | null;
}

const HIDDEN: RunHostChip = { kind: "hidden" };

/**
 * The host a plain Run would use (D-9). With no chat host installed (or its
 * install status not yet read, D-46) every run
 * is on the terminal, so the button is a plain Run; the browser says
 * 'Terminal' instead. A failed read shows no chip; while the default (or, in
 * the browser, the adapter's chat host) loads the chip says so.
 */
export function runHostChipFor(sources: RunHostChipSources): RunHostChip {
  if (sources.browser) {
    if (sources.browserChatHost === null) return { kind: "loading" };
    if (!sources.browserChatHost) return { kind: "host", label: "Terminal" };
  } else if (!sources.chatBuild || (!sources.hasDeviceState &&
      (sources.hostState === "off" || chatHostMissing(sources)))) {
    return HIDDEN;
  }
  if (sources.defaultHost === undefined) {
    return sources.failed && !sources.loading ? HIDDEN : { kind: "loading" };
  }
  return {
    kind: "host",
    label: sources.defaultHost === "t3_thread" ? "Chat" : "Terminal",
  };
}
