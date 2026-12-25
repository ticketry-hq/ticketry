import { useSyncExternalStore } from "react";

import { useCopyText } from "../../../shared/ui/useCopyText";
import type { PhoneRun, PhoneTicket } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { backToDraft, forNewConversation, goesOnFrom, replyKey, runsWithWords } from "../../parts/replyDrafts";
import { ticketSubject, type RunSubject } from "../../parts/runSubject";
import { CLOSED_BEFORE_ANSWER, type UnsentText } from "../../parts/unsentText";

const NOT_SENT = "You had not sent this.";
const FOR_THE_NEXT = "Not sent. The next agent you start here gets it in its reply box.";

interface Move {
  readonly label: string;
  readonly disabled?: boolean;
  run(): void;
}

/**
 * What a run that is over never got: replies that failed, and what was still
 * in its box. It can take no more, so they are for a new conversation, or for
 * the ticket's next agent, and can always be copied.
 */
export function UnsentWords({
  subject,
  run,
}: {
  subject: RunSubject;
  run: Pick<PhoneRun, "id" | "ticketId">;
}) {
  const { board, locked, unsent, showSheet } = usePhoneShell();
  const { outgoing, replies } = useSyncExternalStore(unsent.subscribe, unsent.read);
  const failed = outgoing.filter((reply) => reply.runId === run.id && reply.status === "failed");
  const key = replyKey(run);
  const draft = replies[key]?.trim() ? replies[key] : null;
  const reachesNext = subject.kind === "ticket"
    && goesOnFrom(board, subject.ticket, { ...replies, [key]: "kept" }, false) === key;

  /** `leave` takes them from here, in the same step as they are added there. */
  const toNewConversation = (
    words: string,
    leave: (now: UnsentText) => Partial<UnsentText>,
  ): Move | null => {
    if (subject.kind !== "conversation") return null;
    const { moduleId } = subject.conversation;
    return {
      label: "Use in a new conversation",
      disabled: locked,
      run: () => {
        unsent.update((now) => ({ ...leave(now), ...forNewConversation(words, moduleId)(now) }));
        showSheet({ kind: "conversation", moduleId });
      },
    };
  };

  return (
    <>
      {failed.map((reply) => (
        <Words
          key={reply.requestId}
          text={reply.text}
          problem={reply.problem === CLOSED_BEFORE_ANSWER
            ? "Ticketry closed before your Mac answered. It may have arrived."
            : reply.problem}
          move={toNewConversation(reply.text, (now) => ({
            outgoing: now.outgoing.filter(({ requestId }) => requestId !== reply.requestId),
          })) ?? (reachesNext
            ? { label: "Keep for the next agent", run: () => unsent.update(backToDraft(reply, key)) }
            : null)}
        />
      ))}
      {draft && (
        <Words
          text={draft}
          note={reachesNext ? FOR_THE_NEXT : NOT_SENT}
          move={toNewConversation(draft, ({ replies: { [key]: _, ...others } }) => ({ replies: others }))}
        />
      )}
    </>
  );
}

/** The same for a ticket without an agent, where no chat is left to show them in. */
export function UnsentWordsOfTicket({ ticket }: { ticket: PhoneTicket }) {
  const { unsent } = usePhoneShell();
  const now = useSyncExternalStore(unsent.subscribe, unsent.read);
  return runsWithWords(ticket.id, now).map((id) => (
    <UnsentWords key={id} subject={ticketSubject(ticket)} run={{ id, ticketId: ticket.id }} />
  ));
}

function Words({
  text,
  problem = null,
  note,
  move,
}: {
  text: string;
  /** Why they did not arrive. */
  problem?: string | null;
  note?: string;
  move: Move | null;
}) {
  const { state, textRef, copy } = useCopyText<HTMLDivElement>(text);
  return (
    <div className="entry person">
      <div className="words" ref={textRef}>{text}</div>
      <div className="left-words">
        {problem && <p className="problem" role="alert">{problem}</p>}
        {note && <p>{note}</p>}
        {state === "failed" && (
          <p role="alert">Could not copy. The words are selected: copy them yourself.</p>
        )}
        <div>
          {move && (
            <button type="button" disabled={move.disabled} onClick={move.run}>
              {move.label}
            </button>
          )}
          <button type="button" onClick={() => void copy()}>
            {state === "copied" ? "Copied" : "Copy"}
          </button>
        </div>
      </div>
    </div>
  );
}
