import { useRef } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import type { MergePreview } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { usePanelState } from "../usePanelState";
import { useAgentsInCheckout } from "./agentsInCheckout";
import { gitWorkText } from "./gitWorkWords";
import { useAskedWork, useChangedWhileOpen } from "./useAskedWork";

const short = (commit: string | null) => commit?.slice(0, 7) ?? "";

/** What exactly will be merged into what. Only this preview is ever confirmed. */
export function MergeSheet({ moduleId, ticketId }: { moduleId: string; ticketId: string }) {
  const { useMergePreview } = usePadData().changes;
  const { board, locked, closeSheet } = usePhoneShell();
  const [chosen, setChosen] = usePanelState<string | null>("merge-into", null);
  const preview = useMergePreview(ticketId, chosen, useAgentsInCheckout(board, ticketId));
  const cancel = useRef<HTMLButtonElement>(null);
  const { busy, refused, ask } = useAskedWork(ticketId, cancel);

  const shown = preview.read.status === "ready" ? preview.read.value : null;
  const changed = useChangedWhileOpen(shown?.token ?? null, chosen ?? "");
  const { destinationCommit, token } = shown ?? {};
  // While another branch is read, or could not be, the choice stays open.
  const last = useRef<MergePreview | null>(null);
  if (shown) last.current = shown;
  const known = shown ?? last.current;
  const destination = shown ? shown.destination : chosen;
  const mayMerge = preview.current && shown?.ready && !busy && !locked;
  const merge = () => {
    if (!mayMerge || !destination || !destinationCommit || !token) return;
    ask({ checkout: { moduleId, ticketId }, action: "merge", destination, destinationCommit, token });
  };
  const title = destination ? `Merge into ${destination}?` : "Merge into which branch?";
  const failure = preview.problem ?? (preview.read.status === "failed" && !locked ? preview.read.message : null);
  return (
    <Sheet label="Merge" focusFirst={cancel} className="git-question">
      <h2 className="sheet-title">{title}</h2>
      {known && (
        <dl className="merge-facts">
          <dt>From</dt>
          <dd className="mono">{known.source} <b>{short(shown?.sourceCommit ?? null)}</b></dd>
          <dt>Into</dt>
          <dd className="mono">
            {known.destinations.length > 1 || !destination ? (
              <select
                aria-label="Merge into"
                value={destination ?? ""}
                disabled={busy || locked}
                onChange={(event) => setChosen(event.target.value)}
              >
                {!known.destinations.includes(destination ?? "") && (
                  <option value={destination ?? ""} disabled>{destination ?? "Choose a branch"}</option>
                )}
                {known.destinations.map((branch) => <option key={branch}>{branch}</option>)}
              </select>
            ) : destination}
            {" "}<b>{short(shown?.destinationCommit ?? null)}</b>
          </dd>
          <dt>Folder</dt>
          <dd className="mono">{shown ? shown.folder ?? "Not checked out" : "…"}</dd>
        </dl>
      )}
      {failure && (
        <p className="problem" role="alert">
          The merge could not be read. {failure}{" "}
          <button type="button" className="inline" onClick={preview.again}>Try again</button>
        </p>
      )}
      {refused
        ? <p className="problem" role="alert">{gitWorkText(refused)}</p>
        : changed && <p className="problem" role="alert">This changed while you were looking. Check it again.</p>}
      {preview.current && shown?.reason && <p className="p">{shown.reason}</p>}
      {!preview.current && !failure && !locked && <p className="p mut" role="status">Reading the branches…</p>}
      {locked && <p className="p mut">Your Mac is offline. The merge is read again when it is back.</p>}
      <p className="p mut">A merge moves no ticket.</p>
      <button type="button" className="btn" disabled={!mayMerge} onClick={merge}>
        {busy ? "Merging…" : destination ? `Merge into ${destination}` : "Merge"}
      </button>
      <button ref={cancel} type="button" className="btn sec" onClick={closeSheet}>
        {busy ? "Close" : "Cancel"}
      </button>
    </Sheet>
  );
}
