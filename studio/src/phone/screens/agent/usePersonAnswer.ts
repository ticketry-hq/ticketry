import { usePhoneData } from "../../data/phoneData";
import type { PersonAnswer, PersonRequest } from "../../link/runConversation";
import { useRemembered } from "../../navigation/screenMemory";

export interface AnswerAttempt {
  readonly requestId: string;
  readonly answer: PersonAnswer;
  readonly status: "sending" | "sent" | "failed";
  readonly problem: string | null;
}

/**
 * Answers one request by its id, so a late tap cannot answer a newer one.
 * The same answer after a failure is a retry and keeps its id.
 */
export function usePersonAnswer(runId: string, request: PersonRequest | null, onSent: () => void) {
  const { actions } = usePhoneData();
  const [attempt, setAttempt] = useRemembered<AnswerAttempt | null>(
    `answer:${request?.id ?? ""}`,
    null,
  );

  const send = async (answer: PersonAnswer) => {
    if (!request || attempt?.status === "sending" || attempt?.status === "sent") return;
    const isRetry = attempt && JSON.stringify(attempt.answer) === JSON.stringify(answer);
    const next: AnswerAttempt = {
      requestId: isRetry ? attempt.requestId : crypto.randomUUID(),
      answer,
      status: "sending",
      problem: null,
    };
    setAttempt(next);
    const result = await actions.answer({
      requestId: next.requestId,
      runId,
      personRequestId: request.id,
      answer,
    });
    if (result.ok) {
      setAttempt({ ...next, status: "sent" });
      onSent();
    } else {
      setAttempt({ ...next, status: "failed", problem: result.message });
    }
  };

  return { attempt, send: (answer: PersonAnswer) => void send(answer) };
}

export type SendAnswer = ReturnType<typeof usePersonAnswer>["send"];
