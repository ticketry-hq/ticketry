import type { RunRecord } from "./types";

/** The terminal host: every run before the chat host, and the default. */
export const TERMINAL_RUN_HOST = "terminal";
/** A run on the T3 chat host. */
export const CHAT_RUN_HOST = "t3_thread";

type RunHostFacts = Pick<RunRecord, "host" | "outside_activity_at" | "closed_at">;

/** The host facts as the Apollo run row stores them. */
export function cachedRunHost(run: RunHostFacts): {
  host: string;
  outsideActivityAt: string | null;
  closedAt: string | null;
} {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    outsideActivityAt: run.outside_activity_at ?? null,
    closedAt: run.closed_at ?? null,
  };
}

/** The host facts read back from an Apollo run row written before or after them. */
export function recordRunHost(run: {
  host?: string | null;
  outsideActivityAt?: string | null;
  closedAt?: string | null;
}): RunHostFacts {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    outside_activity_at: run.outsideActivityAt ?? null,
    closed_at: run.closedAt ?? null,
  };
}

/** Whether this run lives on the chat host rather than in a terminal. */
export function isChatHostedRun(run: Pick<RunRecord, "host"> | null | undefined): boolean {
  return run?.host === CHAT_RUN_HOST;
}
