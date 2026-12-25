import type { PhoneConversation, PhoneRun, PhoneTicket } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import type { RunSubject } from "../parts/runSubject";
import { useStoppedHere } from "../parts/stoppedRuns";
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
      <StopRow run={run} />
    </Sheet>
  );
}

function ConversationActions({ conversation }: { conversation: PhoneConversation }) {
  const { locked, showSheet } = usePhoneShell();
  const { id, title, run, ended } = conversation;
  const [stoppedHere] = useStoppedHere(id);
  const live = !ended && !stoppedHere;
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
          <StopRow run={run} />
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

function StopRow({ run }: { run: PhoneRun }) {
  const { locked, showSheet } = usePhoneShell();
  return (
    <button
      type="button"
      className="row danger"
      disabled={locked}
      onClick={() => showSheet({ kind: "stop", run })}
    >
      {run.label === "failed" ? "Clear failed agent…" : "Stop agent…"}
    </button>
  );
}
