import { usePhoneData, type PhoneTicket } from "../../../data/phoneData";
import { agentName } from "../../../parts/agentName";
import { ENDED_WORDS } from "../../../parts/boardSelectors";
import { CappedList } from "../../../parts/CappedList";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { clockTime } from "../../../parts/relativeTime";
import { usePadData } from "../../data/padData";
import type { EarlierRun } from "../../data/ticket/ticketData";
import { usePadShell } from "../../shell/padShellContext";

const FIRST = 5;

/** The ticket's agents that are over: read what was decided, or let one go on. */
export function EarlierRunsSection({ ticket }: { ticket: PhoneTicket }) {
  const phone = usePhoneData();
  const loaded = usePadData().ticket.useEarlierRuns(ticket.id);
  // Most tickets have none, and there is nothing to do about that.
  if (loaded.status === "loading" || (loaded.status === "ready" && !loaded.value.length)) return null;
  return (
    <section aria-label="Earlier chats">
      <h2 className="h">Earlier chats</h2>
      {loaded.status === "failed" ? (
        <p className="p">
          They did not load. {loaded.message}{" "}
          <button type="button" className="inline" onClick={phone.retry}>Try again</button>
        </p>
      ) : (
        <CappedList
          id={`earlier:${ticket.id}`}
          items={loaded.value.map((one) => ({ ...one, id: one.run.id }))}
          first={FIRST}
          row={(one) => <EarlierRow earlier={one} ticket={ticket} />}
        />
      )}
    </section>
  );
}

function EarlierRow({ earlier, ticket }: { earlier: EarlierRun; ticket: PhoneTicket }) {
  const { locked, showSheet } = usePhoneShell();
  const { showTab } = usePadShell();
  const { run, model, endedAt, how, resumable } = earlier;
  const name = agentName(run.agent);
  const when = clockTime(endedAt);
  const words = (
    <>
      <b>{name}</b>
      <small>{[model, `${ENDED_WORDS[how]} ${when}`, !run.chat && "In a terminal"].filter(Boolean).join(" · ")}</small>
    </>
  );
  return (
    <div className="linked-row">
      {run.chat ? (
        <button
          type="button"
          className="agent-row"
          aria-label={`Read the chat with ${name} that ended ${when}`}
          onClick={() => showTab({ screen: "agent", ticketId: ticket.id, runId: run.id })}
        >
          <span className="grow">{words}</span>
        </button>
      ) : (
        <div className="agent-row"><span className="grow">{words}</span></div>
      )}
      {resumable && (
        <button
          type="button"
          className="tool"
          aria-label={`Resume ${name} that ended ${when}`}
          disabled={locked}
          onClick={() => showSheet({
            kind: "panel",
            panel: { part: "ticket", name: "resume", ticketId: ticket.id, runId: run.id, agent: run.agent },
          })}
        >
          Resume…
        </button>
      )}
    </div>
  );
}
