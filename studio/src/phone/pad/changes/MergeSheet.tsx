import { useEffect, useRef, useState } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import type { MergePreview } from "../data/changes/changesData";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { useAgentsInCheckout } from "./agentsInCheckout";
import { gitWorkText } from "./gitWorkWords";
import { useGitWork } from "./useGitWork";

const short = (commit: string | null) => commit?.slice(0, 7) ?? "";

/** What exactly will be merged into what. Only this preview is ever confirmed. */
export function MergeSheet({ moduleId, ticketId }: { moduleId: string; ticketId: string }) {
  const { git, useMergePreview } = usePadData().changes;
  const { board, locked, closeSheet } = usePhoneShell();
  const [chosen, setChosen] = useState<string | null>(null);
  const preview = useMergePreview(ticketId, chosen, useAgentsInCheckout(board, ticketId));
  const work = useGitWork(ticketId);
  const [asked, setAsked] = useState(false);
  const cancel = useRef<HTMLButtonElement>(null);

  const step = asked ? work?.step : undefined;
  const busy = asked && isUnderWay(work);
  // Anything but a no is told on the page behind.
  const settled = step !== undefined && step !== "running" && step !== "refused";
  useEffect(() => {
    if (settled) closeSheet();
  }, [settled, closeSheet]);
  // A no asks again, and asking starts on Cancel.
  useEffect(() => {
    if (step === "refused") cancel.current?.focus();
  }, [step]);

  const shown = preview.read.status === "ready" ? preview.read.value : null;
  const changed = useChangedWhileOpen(shown, chosen);
  const { destination, destinationCommit, token } = shown ?? {};
  const mayMerge = preview.current && shown?.ready && !busy && !locked;
  const merge = () => {
    if (!mayMerge || !destination || !destinationCommit || !token) return;
    setAsked(true);
    git.start({ checkout: { moduleId, ticketId }, action: "merge", destination, destinationCommit, token });
  };
  const title = destination ? `Merge into ${destination}?` : "Merge into which branch?";
  const problem = step === "refused" && work ? gitWorkText(work) : preview.problem;
  return (
    <Sheet label="Merge" focusFirst={cancel} className="git-question">
      <h2 className="sheet-title">{title}</h2>
      {shown && (
        <dl className="merge-facts">
          <dt>From</dt>
          <dd className="mono">{shown.source} <b>{short(shown.sourceCommit)}</b></dd>
          <dt>Into</dt>
          <dd className="mono">
            {shown.destinations.length > 1 || !destination ? (
              <select
                aria-label="Merge into"
                value={destination ?? ""}
                disabled={busy || locked}
                onChange={(event) => setChosen(event.target.value)}
              >
                {!shown.destinations.includes(destination ?? "") && (
                  <option value={destination ?? ""} disabled>{destination ?? "Choose a branch"}</option>
                )}
                {shown.destinations.map((branch) => <option key={branch}>{branch}</option>)}
              </select>
            ) : destination}
            {" "}<b>{short(shown.destinationCommit)}</b>
          </dd>
          <dt>Folder</dt>
          <dd className="mono">{shown.folder ?? "Not checked out"}</dd>
        </dl>
      )}
      {problem
        ? <p className="problem" role="alert">{problem}</p>
        : changed && <p className="problem" role="alert">This changed while you were looking. Check it again.</p>}
      {preview.current && shown?.reason && <p className="p">{shown.reason}</p>}
      {!preview.current && !preview.problem && !locked && <p className="p mut" role="status">Reading the branches…</p>}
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

/** Whether another merge stands here now than the one the person first saw for this branch. */
function useChangedWhileOpen(preview: MergePreview | null, chosen: string | null): boolean {
  const first = useRef<{ chosen: string | null; token: string } | null>(null);
  if (!preview?.token) return false;
  if (first.current?.chosen !== chosen) first.current = { chosen, token: preview.token };
  return first.current.token !== preview.token;
}
