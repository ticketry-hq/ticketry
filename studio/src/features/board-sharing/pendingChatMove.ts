import type { MoveAttempt } from "./chatMoveFeedback";

const keyPrefix = "ticketry:board-chat-move:";
const requestId = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i;

type PendingMoveAttempt = MoveAttempt & { checkoutBlock?: string };

export function readPendingChatMove(runId: string): PendingMoveAttempt | undefined {
  try {
    const saved = localStorage.getItem(keyPrefix + runId);
    if (!saved) return undefined;
    const attempt = JSON.parse(saved);
    if (attempt?.request?.runId === runId &&
        typeof attempt.request.operationId === "string" &&
        requestId.test(attempt.request.operationId) &&
        typeof attempt.request.destinationMacId === "string" && attempt.request.destinationMacId &&
        typeof attempt.destinationName === "string" && typeof attempt.destinationHere === "boolean") {
      return {
        request: {
          runId,
          operationId: attempt.request.operationId,
          destinationMacId: attempt.request.destinationMacId,
        },
        destinationName: attempt.destinationName,
        destinationHere: attempt.destinationHere,
        checkoutBlock: typeof attempt.checkoutBlock === "string" ? attempt.checkoutBlock : undefined,
      };
    }
  } catch { /* Move feedback still works when storage is unavailable. */ }
}

export function savePendingChatMove(runId: string, attempt?: PendingMoveAttempt) {
  try {
    const key = keyPrefix + runId;
    if (attempt) localStorage.setItem(key, JSON.stringify(attempt));
    else localStorage.removeItem(key);
  } catch { /* Move feedback still works when storage is unavailable. */ }
}
