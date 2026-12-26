import type { ReactNode } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { CheckoutRef, Worktree } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { useAgentsInCheckout } from "./agentsInCheckout";

/** The way to the merge, after the other actions, with the Mac's reason when it cannot be. */
export function MergeAction({ checkout, worktree, busy, children }: {
  checkout: CheckoutRef;
  worktree: Worktree | null;
  busy: boolean;
  children: ReactNode;
}) {
  return checkout.ticketId === null || !worktree
    ? <Row>{children}</Row>
    : <Merge moduleId={checkout.moduleId} ticketId={checkout.ticketId} worktree={worktree} busy={busy}>{children}</Merge>;
}

const Row = ({ children }: { children: ReactNode }) => <div className="action-row">{children}</div>;

function Merge({ moduleId, ticketId, worktree, busy, children }: {
  moduleId: string;
  ticketId: string;
  worktree: Worktree;
  busy: boolean;
  children: ReactNode;
}) {
  const { board, locked, showSheet } = usePhoneShell();
  const data = usePadData().changes;
  const stamp = useAgentsInCheckout(board, ticketId);
  const preview = data.useMergePreview(ticketId, null, stamp);
  const conflict = data.useConflict(ticketId, stamp);
  const waiting = conflict.read.status === "ready" && conflict.read.value !== null;
  // Its own section has what can be done about it.
  if (waiting) return <Row>{children}</Row>;

  const shown = preview.read.status === "ready" ? preview.read.value : null;
  const merged = worktree.ahead === 0 && !worktree.dirty && shown?.destination === worktree.base;
  const reason = merged
    ? `Everything here is already in ${worktree.base}.`
    : preview.problem ? `The merge could not be read. ${preview.problem}`
    : shown?.reason && `Not ready to merge: ${shown.reason}`;
  return (
    <>
      {reason && (
        <p>
          {reason}
          {preview.problem && (
            <>
              {" "}
              <button type="button" className="inline" onClick={preview.again}>Try again</button>
            </>
          )}
        </p>
      )}
      <Row>
        {children}
        {!merged && (
          <button
            type="button"
            className="tool"
            aria-haspopup="dialog"
            disabled={locked || busy || !preview.current || !(shown?.ready || shown?.tryAnother)}
            onClick={() => showSheet({ kind: "panel", panel: { part: "changes", name: "merge", moduleId, ticketId } })}
          >
            Merge…
          </button>
        )}
      </Row>
    </>
  );
}
