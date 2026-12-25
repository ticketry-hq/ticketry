import { useRef, useState } from "react";

import { buildMergeConflictPrompt } from "../../../features/agents/worktrees/changes/mergeConflictPrompt";
import { usePhoneData } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { MergeConflict } from "../data/changes/changesData";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { useGitWork } from "./useGitWork";

/** A merge that stopped halfway: its files, and the three ways on. */
export function ConflictSection({ moduleId, ticketId, stamp }: {
  moduleId: string;
  ticketId: string;
  stamp: string;
}) {
  const conflict = usePadData().changes.useConflict(ticketId, stamp);
  if (conflict.read.status !== "ready" || !conflict.read.value) return null;
  return (
    <Conflict
      key={conflict.read.value.mergeId}
      moduleId={moduleId}
      ticketId={ticketId}
      conflict={conflict.read.value}
      current={conflict.current}
      onReadAgain={conflict.again}
    />
  );
}

function Conflict({ moduleId, ticketId, conflict, current, onReadAgain }: {
  moduleId: string;
  ticketId: string;
  conflict: MergeConflict;
  current: boolean;
  onReadAgain: () => void;
}) {
  const { locked, showSheet } = usePhoneShell();
  const helper = useConflictHelper(moduleId, ticketId, conflict);
  const busy = isUnderWay(useGitWork(ticketId)) || helper.busy;
  const { source, destination, folder, files, reason, mergeId } = conflict;
  const settle = (action: "finishMerge" | "abortMerge") => showSheet({
    kind: "panel",
    panel: {
      part: "changes",
      name: "ask",
      request: { checkout: { moduleId, ticketId }, action, mergeId },
      about: { branch: source, base: destination, folder, dirty: false, ahead: 0, unpushed: 0 },
    },
  });
  return (
    <section className="conflict" aria-label="Merge conflict">
      <h2 className="h">{files.length ? "The merge stopped at a conflict" : "The conflict is resolved"}</h2>
      <p className="p">
        <span className="mono">{source}</span> into <span className="mono">{destination}</span>, in{" "}
        <span className="mono">{folder}</span>
      </p>
      {files.length > 0 && (
        <ul aria-label="Files with conflicts">
          {files.map((file) => <li key={file} className="mono">{file}</li>)}
        </ul>
      )}
      {reason && <p className="p">{reason}</p>}
      {(helper.problem ?? helper.blocked) && <p className="problem" role="alert">{helper.problem ?? helper.blocked}</p>}
      <div className="action-row">
        {files.length > 0 && (
          <button
            type="button"
            className="tool primary"
            disabled={locked || busy || helper.blocked !== null}
            onClick={helper.ask}
          >
            {helper.busy ? "Starting the agent…" : "Resolve with an agent"}
          </button>
        )}
        <button
          type="button"
          className={files.length ? "tool" : "tool primary"}
          disabled={locked || busy || !current || files.length > 0}
          aria-haspopup="dialog"
          onClick={() => settle("finishMerge")}
        >
          Finish merge…
        </button>
        <button
          type="button"
          className="tool danger"
          disabled={locked || busy || !current}
          aria-haspopup="dialog"
          onClick={() => settle("abortMerge")}
        >
          Abort merge…
        </button>
        <button type="button" className="tool" disabled={locked || !current} onClick={onReadAgain}>
          Check the files again
        </button>
      </div>
    </section>
  );
}

/**
 * Asks an agent in the module, not on the ticket: the conflict is in the
 * folder the merge goes to, and the ticket's agents work in another one.
 */
function useConflictHelper(moduleId: string, ticketId: string, conflict: MergeConflict) {
  const { actions, conversationOptions } = usePhoneData();
  const { open } = usePhoneShell();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** Kept until the Mac has settled it, so that trying again never starts a second agent. */
  const requestId = useRef<string | null>(null);
  const ask = async () => {
    requestId.current ??= crypto.randomUUID();
    setBusy(true);
    setProblem(null);
    const result = await actions.startConversation({
      requestId: requestId.current,
      moduleId,
      agent: null,
      text: buildMergeConflictPrompt({
        taskId: ticketId,
        sourceBranch: conflict.source,
        destinationBranch: conflict.destination,
        destinationCheckout: conflict.folder,
        unmergedPaths: conflict.files,
      }),
    });
    setBusy(false);
    if (result.ok || result.spent) requestId.current = null;
    if (result.ok) open({ screen: "conversation", runId: result.value.runId });
    else setProblem(result.message);
  };
  return { busy, problem, blocked: conversationOptions(moduleId).blocked, ask: () => void ask() };
}
