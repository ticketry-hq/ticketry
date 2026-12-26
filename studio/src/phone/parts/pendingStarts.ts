import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";

import {
  onlyRun,
  type ActionFailure,
  type ActionResult,
  type PhoneActions,
  type PhoneBoard,
  type PhoneRun,
  type PhoneTicket,
} from "../data/phoneData";
import type { StartInput } from "./phoneShellContext";
import { goesOnFrom, moveReply, replyKey } from "./replyDrafts";
import type { UnsentTextStore } from "./unsentText";

/** After the Mac says yes, how long to wait for the run itself to appear. */
const RUN_ARRIVAL_LIMIT_MS = 60_000;

export interface PendingStart {
  readonly requestId: string;
  readonly ticket: PhoneTicket;
  readonly agent: "claude" | "codex";
  /** `own` leaves the agent to the ticket's state; `mac` is a start Ticketry makes by itself. */
  readonly how: "start" | "build" | "own" | "mac";
  readonly since: string;
  readonly pick?: StartInput["pick"];
  readonly whenTaken?: StartInput["whenTaken"];
  /** The ticket's newest run when this was asked for: seeing that one again is not an answer. */
  readonly newestBefore: string | null;
}

const PENDING_PREFIX = "pending:";

/** True for a start the Mac has not turned into a run yet: there is no chat to read. */
export const isPendingRun = (run: PhoneRun) => run.id.startsWith(PENDING_PREFIX);

export const newestRun = (board: PhoneBoard, ticket: PhoneTicket) =>
  board.runByTicket.get(ticket.id)?.newestId ?? null;

const hasArrived = (board: PhoneBoard, start: PendingStart) => {
  const run = board.runByTicket.get(start.ticket.id);
  return !!run && run.newestId !== start.newestBefore;
};

/** What a reply to this start is kept under, until there is a run to keep it under. */
const pendingReplyKey = ({ requestId, ticket }: PendingStart) =>
  replyKey({ id: PENDING_PREFIX + requestId, ticketId: ticket.id });

/** The board with a "Starting…" run on each ticket whose start is on its way. */
export function withPendingStarts(board: PhoneBoard, starts: readonly PendingStart[]): PhoneBoard {
  const waiting = starts.filter((start) => !hasArrived(board, start));
  if (!waiting.length) return board;
  const runByTicket = new Map(board.runByTicket);
  for (const start of waiting) {
    runByTicket.set(start.ticket.id, onlyRun({
      id: PENDING_PREFIX + start.requestId,
      ticketId: start.ticket.id,
      agent: start.agent,
      label: "starting",
      since: start.since,
      otherMac: null,
      chat: true,
    }));
  }
  return { ...board, runByTicket };
}

function request(actions: PhoneActions, start: PendingStart): Promise<ActionResult> {
  const input = { requestId: start.requestId, ticketId: start.ticket.id };
  const pick = start.pick && { pick: start.pick };
  switch (start.how) {
    case "build": return actions.buildNow(input);
    case "start": return actions.start({ ...input, ...pick, agent: start.agent });
    case "own": return actions.start({ ...input, ...pick, agent: null });
    // The Mac was asked already, by the move.
    case "mac": return Promise.resolve({ ok: true, value: undefined });
  }
}

/**
 * The same ask again, under the same id: when the answer was only lost, the
 * Mac says how it went. Once it has settled that id, a new one is a new try.
 */
function nextTry(start: PendingStart, { spent, moved }: ActionFailure): PendingStart {
  return {
    ...start,
    ...(spent && { requestId: crypto.randomUUID() }),
    ...(moved && { how: "own" }),
  };
}

/**
 * Starts agents and shows it at once. Starting takes the Mac some seconds, so
 * the phone draws "Starting…" itself until the run arrives or the Mac says no.
 */
export function usePendingStarts(
  board: PhoneBoard,
  actions: PhoneActions,
  unsent: UnsentTextStore,
  sayProblem: (text: string, retry?: () => void) => void,
) {
  const [starts, setStarts] = useState<readonly PendingStart[]>([]);
  const latest = useRef(starts);
  latest.current = starts;

  const drop = useCallback(
    (requestId: string) =>
      setStarts((current) => current.filter((start) => start.requestId !== requestId)),
    [],
  );

  const handOver = useCallback(
    (from: string, to: string) => {
      // Told only of a real change: every draft on screen listens.
      if (unsent.read().replies[from]) unsent.update(({ replies }) => ({ replies: moveReply(replies, from, to) }));
    },
    [unsent],
  );

  // What was written while it started belongs to the run that came of it, and to no other.
  useLayoutEffect(() => {
    for (const start of starts) {
      const run = board.runByTicket.get(start.ticket.id);
      if (!run || !hasArrived(board, start)) continue;
      handOver(pendingReplyKey(start), replyKey({ id: run.newestId, ticketId: start.ticket.id }));
    }
    setStarts((current) => {
      const left = current.filter((start) => !hasArrived(board, start));
      return left.length === current.length ? current : left;
    });
  }, [board, starts, handOver]);

  const awaitRun = useCallback(
    ({ requestId, ticket }: PendingStart) =>
      setTimeout(() => {
        if (!latest.current.some((other) => other.requestId === requestId)) return;
        drop(requestId);
        sayProblem(`${ticket.key} has not started yet. Check Ticketry on your Mac.`);
      }, RUN_ARRIVAL_LIMIT_MS),
    [drop, sayProblem],
  );

  const attempt = useCallback(
    async (start: PendingStart) => {
      setStarts((current) => [...current.filter((other) => other.ticket.id !== start.ticket.id), start]);
      const { requestId, ticket } = start;
      const result = await request(actions, start);
      if (result.ok) {
        start.whenTaken?.();
        awaitRun(start);
        return;
      }
      drop(requestId);
      sayProblem(`${ticket.key}: ${result.message}`, () => {
        const next = nextTry(start, result);
        handOver(pendingReplyKey(start), pendingReplyKey(next));
        void attempt(next);
      });
    },
    [actions, awaitRun, drop, handOver, sayProblem],
  );

  const start = useCallback(
    ({ replyFrom, ...input }: StartInput) => {
      const next: PendingStart = {
        ...input,
        requestId: crypto.randomUUID(),
        since: new Date().toISOString(),
        newestBefore: input.newestBefore === undefined
          ? newestRun(board, input.ticket)
          : input.newestBefore,
      };
      const from = replyFrom === undefined
        ? goesOnFrom(board, input.ticket, unsent.read().replies, false)
        : replyFrom;
      if (from) handOver(from, pendingReplyKey(next));
      void attempt(next);
    },
    [attempt, board, handOver, unsent],
  );

  return { board: useMemo(() => withPendingStarts(board, starts), [board, starts]), start };
}
