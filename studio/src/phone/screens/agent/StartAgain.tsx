import { usePhoneShell } from "../../parts/phoneShellContext";
import type { RunSubject } from "../../parts/runSubject";

/** The dock once an agent is over: another run on its ticket, or a new conversation in its module. */
export function StartAgain({ subject, first = false }: { subject: RunSubject; first?: boolean }) {
  const { locked, showSheet } = usePhoneShell();
  return (
    <footer className="dock">
      <button
        type="button"
        className="btn"
        disabled={locked}
        onClick={() =>
          showSheet(
            subject.kind === "ticket"
              ? { kind: "start", ticketId: subject.ticket.id }
              : { kind: "conversation", moduleId: subject.conversation.moduleId },
          )}
      >
        {subject.kind === "conversation" ? "New conversation…" : first ? "Start…" : "Start again…"}
      </button>
    </footer>
  );
}
