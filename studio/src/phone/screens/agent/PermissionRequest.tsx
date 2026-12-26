import type { PermissionDecision, PersonRequest } from "../../link/runConversation";
import { agentName } from "../../parts/agentName";
import { AnswerProblem } from "./AnswerProblem";
import { OPEN_ON_MAC } from "./QuestionCard";
import type { AnswerAttempt, SendAnswer } from "./usePersonAnswer";

const DECISION_WORDS: Readonly<Record<PermissionDecision, string>> = {
  accept: "Allow once",
  acceptForSession: "Allow for this chat",
  decline: "Deny",
};

/** What the agent wants to do, in the chat. The answer sits in the dock, under the thumb. */
export function PermissionCard({ agent, request }: { agent: string; request: PersonRequest }) {
  return (
    <section className="request" data-request aria-label="Permission">
      <small className="request-head">{agentName(agent)} wants to</small>
      <pre className="wants">{request.prompt}</pre>
      {!request.answerable && <p className="warn">{OPEN_ON_MAC}</p>}
    </section>
  );
}

export function PermissionButtons({
  request,
  attempt,
  locked,
  send,
}: {
  request: PersonRequest;
  attempt: AnswerAttempt | null;
  locked: boolean;
  send: SendAnswer;
}) {
  const busy = attempt?.status === "sending" || attempt?.status === "sent";
  const given = attempt && "decision" in attempt.answer ? attempt.answer.decision : null;
  return (
    <div className="decisions">
      <AnswerProblem attempt={attempt} locked={locked} send={send} />
      {request.decisions.map((decision, at) => (
        <button
          key={decision}
          type="button"
          className={at === 0 ? "btn" : "btn sec"}
          disabled={locked || busy}
          onClick={() => send({ decision })}
        >
          {given === decision && attempt?.status === "sending"
            ? "Sending…"
            : given === decision && attempt?.status === "sent"
              ? "Sent"
              : DECISION_WORDS[decision]}
        </button>
      ))}
    </div>
  );
}
