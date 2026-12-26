import { useState } from "react";

import { usePhoneData, type PhoneTicket } from "../../../data/phoneData";
import { clockTime } from "../../../parts/relativeTime";
import { usePadData } from "../../data/padData";

const PAGE = 10;
const MORE = 40;

/** Who moved the ticket, and when. */
export function HistorySection({ ticket }: { ticket: PhoneTicket }) {
  const phone = usePhoneData();
  const [limit, setLimit] = useState(PAGE);
  const loaded = usePadData().ticket.useHistory(ticket.id, limit);
  return (
    <section aria-label="History">
      <h2 className="h">History</h2>
      {loaded.status === "loading" && <p className="p mut">Loading…</p>}
      {loaded.status === "failed" && (
        <p className="p">
          The history did not load. {loaded.message}{" "}
          <button type="button" className="inline" onClick={phone.retry}>Try again</button>
        </p>
      )}
      {loaded.status === "ready" && (loaded.value.lines.length ? (
        <ol className="history">
          {loaded.value.lines.map(({ id, at, text, by }) => (
            <li key={id}>
              <span>{text}</span>
              <small className="mut">{[by, clockTime(at)].filter(Boolean).join(" · ")}</small>
            </li>
          ))}
        </ol>
      ) : (
        <p className="p mut">Nothing has changed yet.</p>
      ))}
      {loaded.status === "ready" && loaded.value.hasOlder && (
        <button type="button" className="inline" onClick={() => setLimit(limit + MORE)}>Show older</button>
      )}
    </section>
  );
}
