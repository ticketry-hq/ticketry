import type { ChatHostState } from "../../../runtime";

/** What the Run item's host chip shows. Rust decides the host; this reports it. */
export type RunHostChip =
  | { readonly kind: "hidden" }
  | { readonly kind: "loading" }
  | { readonly kind: "host"; readonly label: "Terminal" | "Chat" };

export interface RunHostChipSources {
  /** Browser development: no chat host, every run is on the terminal. */
  readonly browser: boolean;
  /** Whether this build offers chat at all. */
  readonly chatBuild: boolean;
  readonly hostState: ChatHostState;
  /** The stored default, once read. */
  readonly defaultHost: string | undefined;
  readonly loading: boolean;
  readonly failed: boolean;
}

const HIDDEN: RunHostChip = { kind: "hidden" };

/**
 * The host a plain Run would use (D-9). With no chat host installed every run
 * is on the terminal, so the button is a plain Run. A failed read shows no
 * chip; while the default loads the chip says so.
 */
export function runHostChipFor(sources: RunHostChipSources): RunHostChip {
  if (sources.browser) return { kind: "host", label: "Terminal" };
  if (!sources.chatBuild || sources.hostState === "off") return HIDDEN;
  if (sources.defaultHost === undefined) {
    return sources.failed && !sources.loading ? HIDDEN : { kind: "loading" };
  }
  return {
    kind: "host",
    label: sources.defaultHost === "t3_thread" ? "Chat" : "Terminal",
  };
}
