import { usePhoneData, type PhoneTicket } from "../../data/phoneData";
import { isFinished } from "../../parts/boardSelectors";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { Worktree } from "../data/changes/changesData";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { usePadShell } from "../shell/padShellContext";
import { useAgentsInCheckout } from "./agentsInCheckout";
import { commits } from "./gitQuestions";
import { GitWorkStatus } from "./GitWorkStatus";
import { useGitWork } from "./useGitWork";
import "./worktree-section.css";

/** Details: the ticket's worktree, and the way to its changes. */
export function WorktreeSection({ ticket }: { ticket: PhoneTicket }) {
  const { board } = usePhoneShell();
  const module = ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  return module?.folderLinked ? <InModule ticket={ticket} moduleId={module.id} /> : null;
}

function InModule({ ticket, moduleId }: { ticket: PhoneTicket; moduleId: string }) {
  const { board } = usePhoneShell();
  const { connection } = usePhoneData();
  const { read, again } = usePadData().changes.useWorktree(ticket.id, useAgentsInCheckout(board, ticket.id));
  const work = useGitWork(read.status === "ready" ? read.value.ownerId : ticket.id);
  if (read.status === "failed") {
    // The board's own banner says that the Mac is away.
    return connection.state !== "live" ? null : (
      <p className="p">
        The worktree did not load. {read.message}{" "}
        <button type="button" className="inline" onClick={again}>Try again</button>
      </p>
    );
  }
  if (read.status === "loading") return null;
  const { value } = read;
  // Nothing is worked on any more, so there is nothing to offer.
  if (value.kind === "no_repo" || (value.kind === "none" && !work && isFinished(board, ticket))) return null;
  return (
    <section className="worktree-section" aria-label="Worktree">
      <h2 className="h">Worktree</h2>
      <Standing ticket={ticket} moduleId={moduleId} worktree={value} busy={isUnderWay(work)} />
      <GitWorkStatus checkout={value.ownerId} />
    </section>
  );
}

function Standing({ ticket, moduleId, worktree, busy }: {
  ticket: PhoneTicket;
  moduleId: string;
  worktree: Worktree;
  busy: boolean;
}) {
  const { board, locked, showSheet } = usePhoneShell();
  const { openChanges } = usePadShell();
  const { ownerId, branch, base, folder, dirty, ahead, fromT3Code, reason } = worktree;
  const owner = ownerId === ticket.id ? null : board.ticketById.get(ownerId);
  const ask = (action: "createWorktree" | "discardWorktree") => showSheet({
    kind: "panel",
    panel: {
      part: "changes",
      name: "ask",
      request: { checkout: { moduleId, ticketId: ownerId }, action },
      about: { branch, base, folder, dirty, ahead, unpushed: 0 },
    },
  });
  if (worktree.kind === "none") {
    return (
      <div className="worktree-row">
        <p className="p mut grow">
          {owner ? `${owner.key} has none yet. This ticket would share it.` : "None yet. Agents work in the module's own folder."}
        </p>
        <button type="button" className="tool" disabled={locked || busy} aria-haspopup="dialog" onClick={() => ask("createWorktree")}>
          Create worktree…
        </button>
      </div>
    );
  }
  return (
    <div className="worktree-row">
      <p className="p grow">
        <span className="mono">{branch}</span>
        <small>
          {ahead > 0 ? `${commits(ahead)} ahead of ${base}` : `Nothing that is not in ${base}`}
          {dirty && ", and changes not committed yet"}
          {owner && `. Shared with ${owner.key}`}
        </small>
        {reason && <small>{reason}</small>}
        {fromT3Code && <small>T3 Code made this one. Discard it in Ticketry on your Mac.</small>}
      </p>
      <button type="button" className="tool primary" onClick={() => openChanges({ moduleId, ticketId: ownerId })}>
        See changes
      </button>
      {!fromT3Code && !owner && (
        <button type="button" className="tool danger" disabled={locked || busy} aria-haspopup="dialog" onClick={() => ask("discardWorktree")}>
          Discard…
        </button>
      )}
    </div>
  );
}
