import type { RunRecord } from "./types";

/** The terminal host: every run before the chat host, and the default. */
export const TERMINAL_RUN_HOST = "terminal";
/** A run on the T3 chat host. */
export const CHAT_RUN_HOST = "t3_thread";

export type RunHostFacts = Pick<RunRecord, "host" | "outside_activity_at" | "closed_at" | "reopened_at">;

function date(value: string | null | undefined): number {
  if (!value) return Number.NEGATIVE_INFINITY;
  // SQLite's timestamps without a zone are stored in UTC.
  const normalized = /^\d{4}-\d{2}-\d{2} \d/.test(value) ? value.replace(" ", "T") + "Z" : value;
  const parsed = Date.parse(normalized);
  return Number.isNaN(parsed) ? Number.NEGATIVE_INFINITY : parsed;
}

export function chatCloseStamp(facts: Partial<RunHostFacts>, observedAt?: string): number {
  return Math.max(date(facts.closed_at), date(facts.reopened_at), date(observedAt));
}

export function preserveNewerChatHostFacts(current: RunRecord, incoming: RunRecord): RunRecord {
  if (incoming.host !== CHAT_RUN_HOST || chatCloseStamp(incoming) >= chatCloseStamp(current)) {
    return incoming;
  }
  return { ...incoming, closed_at: current.closed_at, reopened_at: current.reopened_at,
    outside_activity_at: current.outside_activity_at };
}

/** The host facts as the Apollo run row stores them. */
export function cachedRunHost(run: RunHostFacts): {
  host: string;
  outsideActivityAt: string | null;
  closedAt: string | null;
  reopenedAt: string | null;
} {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    outsideActivityAt: run.outside_activity_at ?? null,
    closedAt: run.closed_at ?? null,
    reopenedAt: run.reopened_at ?? null,
  };
}

/** The host facts read back from an Apollo run row written before or after them. */
export function recordRunHost(run: {
  host?: string | null;
  outsideActivityAt?: string | null;
  closedAt?: string | null;
  reopenedAt?: string | null;
}): RunHostFacts {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    outside_activity_at: run.outsideActivityAt ?? null,
    closed_at: run.closedAt ?? null,
    reopened_at: run.reopenedAt ?? null,
  };
}

/** Whether this run lives on the chat host rather than in a terminal. */
export function isChatHostedRun(run: Pick<RunRecord, "host"> | null | undefined): boolean {
  return run?.host === CHAT_RUN_HOST;
}
