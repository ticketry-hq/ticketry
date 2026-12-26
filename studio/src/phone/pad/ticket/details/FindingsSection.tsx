import { usePhoneData, type PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { readableColor } from "../../../parts/readableColor";
import { usePadData } from "../../data/padData";
import type { Finding } from "../../data/ticket/ticketData";
import { usePadShell } from "../../shell/padShellContext";

/** What the review of a Story found, with its place in the code. Nothing outside Review. */
export function FindingsSection({ ticket }: { ticket: PhoneTicket }) {
  const phone = usePhoneData();
  const loaded = usePadData().ticket.useFindings(ticket.id);
  if (!loaded) return null;
  const queued = loaded.status === "ready" ? loaded.value.filter((one) => one.queued).length : 0;
  return (
    <section aria-label="Review findings">
      <div className="section-head">
        <h2 className="h">Review findings</h2>
        {queued > 0 && <span className="mut">{queued} {queued === 1 ? "fix" : "fixes"} queued</span>}
      </div>
      {loaded.status === "loading" && <p className="p mut">Loading…</p>}
      {loaded.status === "failed" && (
        <p className="p">
          The findings did not load. {loaded.message}{" "}
          <button type="button" className="inline" onClick={phone.retry}>Try again</button>
        </p>
      )}
      {loaded.status === "ready" && !loaded.value.length && <p className="p mut">No findings.</p>}
      {loaded.status === "ready" && loaded.value.map((finding) => (
        <FindingRow key={finding.id} finding={finding} ticket={ticket} />
      ))}
    </section>
  );
}

function FindingRow({ finding, ticket }: { finding: Finding; ticket: PhoneTicket }) {
  const { board, locked, showSheet } = usePhoneShell();
  const { openTicket, openChanges } = usePadShell();
  const { id, key, name, state, location, settled } = finding;
  const { moduleId } = ticket;
  const words = (
    <>
      <b>{name}</b>
      <small>
        <span className="mono">{key}</span>
        {state && <> · <span style={{ color: readableColor(state.color) }}>{state.name}</span></>}
      </small>
      {location && (
        <small className="mono finding-place">
          {location.path}:{location.lineStart}-{location.lineEnd}
        </small>
      )}
    </>
  );
  return (
    <div className={settled ? "finding settled" : "finding"}>
      {/* A cancelled one is archived, so there is no ticket to open. */}
      {board.ticketById.has(id) ? (
        <button type="button" className="finding-words" onClick={() => openTicket(id)}>{words}</button>
      ) : (
        <div className="finding-words">{words}</div>
      )}
      <div className="finding-actions">
        {location && moduleId && (
          <button
            type="button"
            className="tool"
            aria-label={`Open the file of ${key}`}
            onClick={() => openChanges({ moduleId, ticketId: ticket.id, file: location.path })}
          >
            Open file
          </button>
        )}
        {!settled && (
          <button
            type="button"
            className="tool danger"
            aria-label={`Cancel ${key}`}
            disabled={locked}
            onClick={() => showSheet({
              kind: "panel",
              panel: {
                part: "ticket", name: "cancel-finding", ticketId: ticket.id, findingId: id, findingKey: key,
              },
            })}
          >
            Cancel…
          </button>
        )}
      </div>
    </div>
  );
}
