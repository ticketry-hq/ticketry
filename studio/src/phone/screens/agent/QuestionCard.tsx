import { useEffect, useRef } from "react";

import type { PersonRequest } from "../../link/runConversation";
import { CheckIcon } from "../../parts/icons";
import { AnswerProblem } from "./AnswerProblem";
import type { AnswerAttempt, SendAnswer } from "./usePersonAnswer";
import type { QuestionSteps } from "./useQuestionSteps";

export const OPEN_ON_MAC = "The agent is no longer waiting here. Open it in Ticketry on your Mac to answer.";

export function QuestionCard({
  request,
  steps,
  attempt,
  locked,
  send,
}: {
  request: PersonRequest;
  steps: QuestionSteps | null;
  attempt: AnswerAttempt | null;
  locked: boolean;
  send: SendAnswer;
}) {
  const card = useRef<HTMLElement>(null);
  const at = steps?.at ?? 0;
  const shownAt = useRef(at);

  // The next question can be shorter or taller; start each one at its top.
  useEffect(() => {
    if (shownAt.current !== at) card.current?.scrollIntoView?.({ block: "start" });
    shownAt.current = at;
  }, [at]);

  if (!request.answerable || !steps) {
    return (
      <section className="request" data-request aria-label="Question" ref={card}>
        <p className="asked">{steps?.question.question ?? request.prompt}</p>
        {steps?.question.options.map((option) => (
          <p className="p choice" key={option.label}>
            {option.label}
          </p>
        ))}
        <p className="warn">{OPEN_ON_MAC}</p>
      </section>
    );
  }

  const { question, count, picked, typed } = steps;
  const busy = attempt?.status === "sending" || attempt?.status === "sent";
  const last = at === count - 1;
  return (
    <section className="request" data-request aria-label="Question" ref={card}>
      <small className="request-head">
        <span>{question.header ?? "Question"}</span>
        {/* In the card's one fixed line, so sending moves nothing. */}
        <span role="status">
          {attempt?.status === "sending"
            ? "Sending…"
            : attempt?.status === "sent"
              ? "Sent"
              : count > 1 && `${at + 1} of ${count}`}
        </span>
      </small>
      <p className="asked">{question.question}</p>
      {question.multiSelect && <small className="mut">Choose any</small>}
      {question.options.map((option) => (
        <Option
          key={option.label}
          name={option.label}
          hint={option.description}
          chosen={picked.includes(option.label)}
          tick={question.multiSelect}
          disabled={locked || busy}
          onPick={() => steps.pick(option.label)}
        />
      ))}
      {typed && (
        <Option
          name={typed}
          hint="Your words"
          chosen
          tick={question.multiSelect}
          disabled={locked || busy}
          onPick={steps.pickTyped}
        />
      )}
      <div className="request-foot">
        {at > 0 && (
          <button type="button" className="btn sec" disabled={busy} onClick={steps.previous}>
            Previous
          </button>
        )}
        {question.multiSelect && (
          <button
            type="button"
            className="btn"
            disabled={locked || busy || !(picked.length || typed)}
            onClick={steps.confirm}
          >
            {last ? "Send answer" : "Next"}
          </button>
        )}
      </div>
      {steps.asSent && <AnswerProblem attempt={attempt} locked={locked} send={send} />}
    </section>
  );
}

function Option({
  name,
  hint,
  chosen,
  tick,
  disabled,
  onPick,
}: {
  name: string;
  hint?: string | null;
  chosen: boolean;
  tick: boolean;
  disabled: boolean;
  onPick: () => void;
}) {
  return (
    <button type="button" className="opt" aria-pressed={chosen} disabled={disabled} onClick={onPick}>
      {tick && (
        <span className="tick" aria-hidden="true">
          {chosen && <CheckIcon />}
        </span>
      )}
      <span className="grow">
        <b>{name}</b>
        {hint && <small>{hint}</small>}
      </span>
    </button>
  );
}
