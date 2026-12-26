import { usePhoneShell } from "../../parts/phoneShellContext";
import { FoldIcon } from "../../parts/icons";
import type { CheckoutChanges, CheckoutRef, Fresh } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { usePadShell } from "../shell/padShellContext";
import { commits } from "./gitQuestions";

/** Which checkout this is, how it stands, and the way to another one. */
export function ChangesHeader({ checkout, name, branch, changes }: {
  checkout: CheckoutRef;
  name: string;
  branch: string | null;
  changes: Pick<Fresh<unknown>, "current" | "problem">;
}) {
  const { board, locked, showSheet } = usePhoneShell();
  const { openTicket } = usePadShell();
  const { refresh } = usePadData().changes;
  const ticket = checkout.ticketId ? board.ticketById.get(checkout.ticketId) : undefined;
  return (
    <header className="work-head changes-head">
      <div className="grow">
        <small className="crumbs">
          <span>{board.moduleById.get(checkout.moduleId)?.name} › Changes</span>
          {ticket && (
            <>
              <span> › </span>
              <button type="button" className="crumb" onClick={() => openTicket(ticket.id)}>{ticket.key}</button>
            </>
          )}
        </small>
        <h1>{name}</h1>
        {branch && <small className="mono">{branch}</small>}
      </div>
      <button type="button" className="tool" disabled={locked || (!changes.current && !changes.problem)} onClick={refresh}>
        {changes.current || locked || changes.problem ? "Refresh" : "Reading…"}
      </button>
      <button
        type="button"
        className="tool"
        aria-haspopup="dialog"
        onClick={() => showSheet({ kind: "panel", panel: { part: "changes", name: "checkouts", ...checkout } })}
      >
        Other checkout
        <span className="down"><FoldIcon /></span>
      </button>
    </header>
  );
}

/** “4 commits, 2 not pushed, changes not committed yet”. */
export function standing({ commits: count, unpushed, dirty }: CheckoutChanges): string {
  const facts = [
    count > 0 && commits(count),
    unpushed > 0 && `${unpushed === count ? "none" : unpushed} ${unpushed === count ? "pushed yet" : "not pushed"}`,
    dirty && "changes not committed yet",
  ].filter(Boolean).join(", ");
  return facts.charAt(0).toUpperCase() + facts.slice(1);
}
