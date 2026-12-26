import type { PhoneConversation, PhoneRun, PhoneTicket } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import { conversationSubject, isOverByFailure, ticketSubject, type RunSubject } from "../parts/runSubject";
import { useConversationIsLive } from "../parts/stoppedRuns";
import { TicketKey } from "../parts/TicketRow";
import { Sheet } from "./Sheet";

export function MoreSheet({ run, subject }: { run: PhoneRun; subject: RunSubject }) {
  return subject.kind === "ticket" ? (
    <TicketActions run={run} ticket={subject.ticket} />
  ) : (
    <ConversationActions conversation={subject.conversation} />
  );
}

function TicketActions({ run, ticket }: { run: PhoneRun; ticket: PhoneTicket }) {
  const { open } = usePhoneShell();
  return (
    <Sheet label={`${ticket.key} actions`}>
      <h2 className="sheet-title">
        <TicketKey ticket={ticket} /> {ticket.name}
      </h2>
      <button
        type="button"
        className="row"
        onClick={() => open({ screen: "ticket", ticketId: ticket.id })}
      >
        View ticket
      </button>
      <StopRow run={run} subject={ticketSubject(ticket)} />
    </Sheet>
  );
}

function ConversationActions({ conversation }: { conversation: PhoneConversation }) {
  const { locked, showSheet } = usePhoneShell();
  const { id, title, run } = conversation;
  const live = useConversationIsLive(conversation);
  return (
    <Sheet label={`${title} actions`}>
      <h2 className="sheet-title">{title}</h2>
      {live && (
        <>
          <button
            type="button"
            className="row"
            disabled={locked}
            onClick={() => showSheet({ kind: "rename", conversationId: id })}
          >
            Rename…
          </button>
          <StopRow run={run} subject={conversationSubject(conversation)} />
        </>
      )}
      <button
        type="button"
        className="row danger"
        disabled={locked}
        onClick={() => showSheet({ kind: "close", conversationId: id })}
      >
        Close chat…
      </button>
    </Sheet>
  );
}

function StopRow({ run, subject }: { run: PhoneRun; subject: RunSubject }) {
  const { locked, showSheet } = usePhoneShell();
  return (
    <button
      type="button"
      className="row danger"
      disabled={locked}
      onClick={() => showSheet({ kind: "stop", run })}
    >
      {isOverByFailure(subject, run) ? "Clear failed agent…" : "Stop agent…"}
    </button>
  );
}
