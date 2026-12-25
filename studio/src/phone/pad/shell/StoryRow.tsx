import type { PhoneTicket } from "../../data/phoneData";
import { useRemembered } from "../../navigation/screenMemory";
import { FoldIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { TicketColumnRow } from "./ColumnRow";
import { waitingUnder } from "./storyWaits";
import { WaitingCount } from "./WaitingCount";

/** A Story, and under it the sub-tickets the person unfolded. */
export function StoryRow({ ticket }: { ticket: PhoneTicket }) {
  const { board } = usePhoneShell();
  const [open, setOpen] = useRemembered(`children:${ticket.id}`, false);
  const children = board.childrenOf.get(ticket.id) ?? [];
  const waiting = children.reduce((sum, child) => sum + waitingUnder(board, child), 0);
  return (
    <>
      <div className="story-row">
        {children.length > 0 && (
          <button
            type="button"
            className="twist"
            aria-expanded={open}
            aria-label={`Sub-tickets of ${ticket.key}`}
            onClick={() => setOpen(!open)}
          >
            <FoldIcon />
          </button>
        )}
        <TicketColumnRow ticket={ticket} />
        {!open && waiting > 0 && <WaitingCount count={waiting} />}
      </div>
      {open && children.map((child) => <TicketColumnRow key={child.id} ticket={child} isChild />)}
    </>
  );
}
