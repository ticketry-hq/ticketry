import type { ReactNode } from "react";

import type { PhoneRun } from "../../data/phoneData";
import { agentName } from "../../parts/agentName";
import { BackIcon, MoreIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Since } from "../../parts/relativeTime";
import type { RunSubject } from "../../parts/runSubject";
import { RunChip, TicketKey } from "../../parts/TicketRow";

export function AgentHeader({
  subject,
  run,
  over,
  hasMore,
}: {
  subject: RunSubject;
  run: PhoneRun | null;
  /** How it is over, or null to show the run's own label. */
  over: string | null;
  hasMore: boolean;
}) {
  const { back, showSheet } = usePhoneShell();
  return (
    <header className="head">
      <button type="button" className="icon" aria-label="Back" onClick={back}>
        <BackIcon />
      </button>
      <Title subject={subject}>
        {run && (
          <>
            {" · "}
            <span className={`agent-name ${run.agent}`}>{agentName(run.agent)}</span>
            {" · "}
            {over ? <span>{over}</span> : <LiveStatus run={run} />}
          </>
        )}
      </Title>
      {run && hasMore && (
        <button
          type="button"
          className="icon"
          aria-label="More actions"
          onClick={() => showSheet({ kind: "more", run })}
        >
          <MoreIcon />
        </button>
      )}
    </header>
  );
}

/** A ticket's leads to the ticket; a conversation has nothing behind it. */
function Title({ subject, children }: { subject: RunSubject; children: ReactNode }) {
  const { board, open } = usePhoneShell();
  if (subject.kind === "conversation") {
    const { title, moduleId } = subject.conversation;
    return (
      <div className="title">
        <b>{title}</b>
        <small>
          {board.moduleById.get(moduleId)?.name}
          {children}
        </small>
      </div>
    );
  }
  const { ticket } = subject;
  return (
    <button
      type="button"
      className="title"
      onClick={() => open({ screen: "ticket", ticketId: ticket.id })}
    >
      <b>{ticket.name}</b>
      <small>
        <TicketKey ticket={ticket} />
        {children}
      </small>
    </button>
  );
}

function LiveStatus({ run }: { run: PhoneRun }) {
  return (
    <>
      <RunChip run={run} />
      {run.label !== "starting" && (
        <>
          {" "}
          <Since at={run.since} />
        </>
      )}
    </>
  );
}
