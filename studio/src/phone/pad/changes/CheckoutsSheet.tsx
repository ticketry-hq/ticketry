import { usePhoneShell } from "../../parts/phoneShellContext";
import { RunChip } from "../../parts/TicketRow";
import { Sheet } from "../../sheets/Sheet";
import { usePadData } from "../data/padData";
import { usePadShell } from "../shell/padShellContext";

/** The module's own folder and the worktree of each ticket that has one. */
export function CheckoutsSheet({ moduleId, ticketId }: { moduleId: string; ticketId: string | null }) {
  const { board, closeSheet } = usePhoneShell();
  const { showTab } = usePadShell();
  const { read, problem, again } = usePadData().changes.useCheckouts(moduleId);
  const choose = (next: string | null) => {
    closeSheet();
    if (next !== ticketId) showTab({ screen: "changes", moduleId, ticketId: next });
  };
  return (
    <Sheet label="Show changes in">
      <h2 className="sheet-title">Show changes in</h2>
      <button type="button" className="opt" aria-pressed={ticketId === null} onClick={() => choose(null)}>
        <span className="grow">
          <b>{board.moduleById.get(moduleId)?.name}</b>
          <small>The module's own folder</small>
        </span>
      </button>
      {read.status === "ready" && read.value.map((one) => {
        const run = one.ticketId ? board.runByTicket.get(one.ticketId) : undefined;
        return (
          <button
            key={one.ticketId}
            type="button"
            className="opt"
            aria-pressed={one.ticketId === ticketId}
            onClick={() => choose(one.ticketId)}
          >
            <span className="grow">
              <b>{one.name}</b>
              <small className="mono">{one.branch}</small>
            </span>
            {run && <RunChip run={run} />}
          </button>
        );
      })}
      {read.status === "ready" && read.value.length === 0 && (
        <p className="p mut">No ticket here has a worktree.</p>
      )}
      {read.status === "loading" && <p className="p mut">Loading the worktrees…</p>}
      {(problem || read.status === "failed") && (
        <p className="p">
          The worktrees did not load. {problem ?? (read.status === "failed" && read.message)}{" "}
          <button type="button" className="inline" onClick={again}>Try again</button>
        </p>
      )}
    </Sheet>
  );
}
