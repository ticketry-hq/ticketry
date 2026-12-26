import { useRef } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import type { Worktree } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { useAgentsInCheckout } from "./agentsInCheckout";
import { gitQuestion } from "./gitQuestions";
import { gitWorkText } from "./gitWorkWords";
import { useAskedWork, useChangedWhileOpen } from "./useAskedWork";

/**
 * Says what is lost with a worktree, as the Mac tells it now: work goes on
 * there without a word to this app, and nothing brings back what was deleted.
 */
export function DiscardSheet({ moduleId, ticketId }: { moduleId: string; ticketId: string }) {
  const { board, locked, closeSheet } = usePhoneShell();
  const cancel = useRef<HTMLButtonElement>(null);
  const { read, current, problem, again } =
    usePadData().changes.useWorktree(ticketId, useAgentsInCheckout(board, ticketId));
  const { busy, refused, ask } = useAskedWork(ticketId, cancel);
  const worktree = current && read.status === "ready" ? read.value : null;
  const changed = useChangedWhileOpen(worktree && `${worktree.dirty} ${worktree.ahead}`);
  const failure = problem ?? (read.status === "failed" ? read.message : null);
  const isGone = worktree !== null && worktree.kind !== "worktree";
  const { title, lines, yes } = questionAbout(worktree);
  return (
    <Sheet label={title} focusFirst={cancel} className="git-question">
      <h2 className="sheet-title">{title}</h2>
      {isGone
        ? <p className="p">It is gone already.</p>
        : worktree && lines.map((line) => <p key={line} className="p">{line}</p>)}
      {refused
        ? <p className="problem" role="alert">{gitWorkText(refused)}</p>
        : changed && !isGone && <p className="problem" role="alert">This changed while you were looking. Check it again.</p>}
      {!worktree && !busy && (locked
        ? <p className="p mut">Your Mac is offline. What would be lost is read again when it is back.</p>
        : failure
          ? (
            <p className="problem" role="alert">
              What would be lost could not be read. {failure}{" "}
              <button type="button" className="inline" onClick={again}>Try again</button>
            </p>
          )
          : <p className="p mut" role="status">Reading what would be lost…</p>)}
      {!isGone && (
        <button
          type="button"
          className="btn stop"
          disabled={locked || busy || !worktree}
          onClick={() => {
            if (!worktree) return;
            const { dirty, ahead } = worktree;
            ask({ checkout: { moduleId, ticketId }, action: "discardWorktree", confirmed: { dirty, ahead } });
          }}
        >
          {busy ? "Discarding…" : yes}
        </button>
      )}
      <button ref={cancel} type="button" className="btn sec" onClick={closeSheet}>
        {busy || isGone ? "Close" : "Cancel"}
      </button>
    </Sheet>
  );
}

const questionAbout = (worktree: Worktree | null) => gitQuestion("discardWorktree", {
  branch: worktree?.branch ?? null,
  base: worktree?.base ?? null,
  folder: worktree?.folder ?? null,
  dirty: worktree?.dirty ?? false,
  ahead: worktree?.ahead ?? 0,
  unpushed: 0,
});
