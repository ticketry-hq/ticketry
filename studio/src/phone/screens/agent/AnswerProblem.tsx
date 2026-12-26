import type { AnswerAttempt, SendAnswer } from "./usePersonAnswer";

/** A failed answer, with Retry. Choosing something else instead is also fine. */
export function AnswerProblem({
  attempt,
  locked,
  send,
}: {
  attempt: AnswerAttempt | null;
  locked: boolean;
  send: SendAnswer;
}) {
  if (attempt?.status !== "failed") return null;
  return (
    <div className="not-sent" role="alert">
      <span>{attempt.problem}</span>
      <button type="button" disabled={locked} onClick={() => send(attempt.answer)}>
        Retry
      </button>
    </div>
  );
}
