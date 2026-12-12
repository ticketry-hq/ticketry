import { useCallback, useMemo } from "react";
import type { ChatMoveOutcome, ChatMoveRequest } from "../../runtime/moveChat";
import { createApolloStore } from "../../shared/apollo/localState";
import { readPendingChatMove, savePendingChatMove } from "./pendingChatMove";

export interface MoveAttempt {
  request: ChatMoveRequest;
  destinationName: string;
  destinationHere: boolean;
}

export type MoveFeedback =
  | { kind: "moving"; attempt: MoveAttempt }
  | { kind: "moved"; attempt: MoveAttempt; presented?: boolean; outcome: Extract<ChatMoveOutcome, { kind: "moved" }> }
  | { kind: "refused"; message: string; codeCopied: boolean; retrySameOperation: boolean; attempt: MoveAttempt }
  | { kind: "pending"; attempt: MoveAttempt; checkoutBlock?: string }
  | { kind: "conflict"; prompt: string; resolutionError?: string; resolutionUnconfirmed?: boolean };

export type MoveFeedbackByRun = Record<string, MoveFeedback | null>;
const noMoveFeedback: MoveFeedbackByRun = {};
const useFeedback = createApolloStore<MoveFeedbackByRun>("board-chat-move-feedback", () => noMoveFeedback);

export function useChatMoveFeedback(): MoveFeedbackByRun {
  return useFeedback((state) => Object.keys(state).length ? state : noMoveFeedback);
}

export function readMoveFeedback(runId: string): MoveFeedback | null {
  return useFeedback.getState()[runId] ?? null;
}

export function writeMoveFeedback(runId: string, feedback: MoveFeedback | null) {
  const pending = feedback?.kind === "pending"
    ? { ...feedback.attempt, checkoutBlock: feedback.checkoutBlock }
    : feedback?.kind === "moving" ? feedback.attempt : undefined;
  savePendingChatMove(runId, pending);
  useFeedback.setState({ [runId]: feedback });
}

export function useMoveFeedback(runId: string | undefined): MoveFeedback | null {
  const restored = useMemo<MoveFeedback | null>(() => {
    const saved = runId ? readPendingChatMove(runId) : undefined;
    if (!saved) return null;
    const { checkoutBlock, ...attempt } = saved;
    return { kind: "pending", attempt, checkoutBlock };
  }, [runId]);
  const select = useCallback((state: MoveFeedbackByRun) => runId ? state[runId] : undefined, [runId]);
  const feedback = useFeedback(select);
  return feedback === undefined ? restored : feedback;
}
