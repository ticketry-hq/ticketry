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
  | { kind: "pending"; attempt: MoveAttempt }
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
  savePendingChatMove(runId, feedback?.kind === "moving" || feedback?.kind === "pending" ? feedback.attempt : undefined);
  useFeedback.setState({ [runId]: feedback });
}

export function useMoveFeedback(runId: string | undefined): MoveFeedback | null {
  const restored = useMemo<MoveFeedback | null>(() => {
    const attempt = runId ? readPendingChatMove(runId) : undefined;
    return attempt ? { kind: "pending", attempt } : null;
  }, [runId]);
  const select = useCallback((state: MoveFeedbackByRun) => runId ? state[runId] : undefined, [runId]);
  const feedback = useFeedback(select);
  return feedback === undefined ? restored : feedback;
}
