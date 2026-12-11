import type { RunRecord } from "./types";

/** The terminal host: every run before the chat host, and the default. */
export const TERMINAL_RUN_HOST = "terminal";
/** A run on the T3 chat host. */
export const CHAT_RUN_HOST = "t3_thread";

type RunHostFacts = Pick<RunRecord, "host" | "workflow_chat" | "outside_activity_at" | "closed_at">;

/** The host facts as the Apollo run row stores them. */
export function cachedRunHost(run: RunHostFacts): {
  host: string;
  workflowChat: boolean;
  outsideActivityAt: string | null;
  closedAt: string | null;
} {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    workflowChat: run.workflow_chat ?? false,
    outsideActivityAt: run.outside_activity_at ?? null,
    closedAt: run.closed_at ?? null,
  };
}

/** The host facts read back from an Apollo run row written before or after them. */
export function recordRunHost(run: {
  host?: string | null;
  workflowChat?: boolean | null;
  outsideActivityAt?: string | null;
  closedAt?: string | null;
}): RunHostFacts {
  return {
    host: run.host ?? TERMINAL_RUN_HOST,
    workflow_chat: run.workflowChat ?? false,
    outside_activity_at: run.outsideActivityAt ?? null,
    closed_at: run.closedAt ?? null,
  };
}

/** Whether this run lives on the chat host rather than in a terminal. */
export function isChatHostedRun(run: Pick<RunRecord, "host"> | null | undefined): boolean {
  return run?.host === CHAT_RUN_HOST;
}
