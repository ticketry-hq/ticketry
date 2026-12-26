import type { PersonQuestion, PersonRequest } from "../../link/runConversation";
import { useRemembered } from "../../navigation/screenMemory";
import type { AnswerAttempt, SendAnswer } from "./usePersonAnswer";

interface Progress {
  readonly at: number;
  /** The options pressed, by question id. */
  readonly picked: Readonly<Record<string, readonly string[]>>;
  /** The person's own words, by question id. */
  readonly typed: Readonly<Record<string, string>>;
  readonly answers: Readonly<Record<string, string>>;
}

const START: Progress = { at: 0, picked: {}, typed: {}, answers: {} };

export interface QuestionSteps {
  readonly question: PersonQuestion;
  readonly at: number;
  readonly count: number;
  readonly picked: readonly string[];
  /** The person's own words for this question, once given. */
  readonly typed: string;
  /** False once something was changed after a failed try, which Retry would not send. */
  readonly asSent: boolean;
  /** An option of a single choice answers at once; of several, it only marks. */
  pick(label: string): void;
  /** Several-choice only: go on with what is marked. */
  confirm(): void;
  /** The person's own words, added to whatever is marked. */
  type(text: string): void;
  /** The words given before: of a single choice they answer again; of several, they go. */
  pickTyped(): void;
  previous(): void;
}

/** One question at a time; the last answer sends them all together. */
export function useQuestionSteps(
  request: PersonRequest | null,
  attempt: AnswerAttempt | null,
  send: SendAnswer,
): QuestionSteps | null {
  const [progress, setProgress] = useRemembered(`question:${request?.id ?? ""}`, START);
  if (!request?.questions.length) return null;
  const { questions } = request;
  const at = Math.min(progress.at, questions.length - 1);
  const question = questions[at];
  const picked = progress.picked[question.id] ?? [];
  const typed = progress.typed[question.id] ?? "";
  const last = at === questions.length - 1;
  const settled = attempt?.status === "sending" || attempt?.status === "sent";

  const answer = (choices: readonly string[], words: string) => {
    const text = [...choices, words].filter(Boolean).join(", ");
    if (settled || !text) return;
    const answers = { ...progress.answers, [question.id]: text };
    setProgress({
      at: last ? at : at + 1,
      picked: { ...progress.picked, [question.id]: choices },
      typed: { ...progress.typed, [question.id]: words },
      answers,
    });
    if (last) send({ answers });
  };
  /** Marks without answering, so the answer given before no longer stands. */
  const mark = (choices: readonly string[], words: string) => {
    const { [question.id]: _, ...answers } = progress.answers;
    setProgress({
      at,
      picked: { ...progress.picked, [question.id]: choices },
      typed: { ...progress.typed, [question.id]: words },
      answers,
    });
  };

  return {
    question,
    at,
    count: questions.length,
    picked,
    typed,
    asSent: last && JSON.stringify({ answers: progress.answers }) === JSON.stringify(attempt?.answer),
    pick: (label) => {
      if (settled) return;
      if (!question.multiSelect) {
        answer([label], "");
        return;
      }
      const marked = picked.includes(label)
        ? picked.filter((other) => other !== label)
        : // In the order they are shown, however they were tapped.
          question.options.map((option) => option.label).filter((other) => other === label || picked.includes(other));
      mark(marked, typed);
    },
    confirm: () => answer(picked, typed),
    type: (text) => answer(question.multiSelect ? picked : [], text),
    pickTyped: () => {
      if (settled) return;
      if (question.multiSelect) mark(picked, "");
      else answer([], typed);
    },
    previous: () => !settled && at > 0 && setProgress({ ...progress, at: at - 1 }),
  };
}
