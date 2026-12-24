import type { PhoneTicket } from "../data/phoneData";
import { useRemembered } from "../navigation/screenMemory";
import { TicketRow } from "./TicketRow";

/** About four screens of rows; the board has states with a thousand tickets. */
const FIRST = 40;
const MORE = 100;

/** A ticket list that draws only as far as the person asked, and remembers how far that was. */
export function CappedList({
  id,
  tickets,
  showModule,
}: {
  id: string;
  tickets: readonly PhoneTicket[];
  showModule?: boolean;
}) {
  const [shown, setShown] = useRemembered(`shown:${id}`, FIRST);
  const left = tickets.length - shown;
  return (
    <>
      {tickets.slice(0, shown).map((ticket) => (
        <TicketRow key={ticket.id} ticket={ticket} showModule={showModule} />
      ))}
      {left > 0 && (
        <button type="button" className="show-more" onClick={() => setShown(shown + MORE)}>
          Show more <span className="mut">{left} left</span>
        </button>
      )}
    </>
  );
}
