import { useState } from "react";

import { usePhoneData } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { MergeConflict } from "../data/changes/changesData";
import { isUnderWay } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";
import { useConflictHelper } from "./useConflictHelper";
import { useGitWork } from "./useGitWork";

/** A merge that stopped halfway: its files, and the three ways on. */
export function ConflictSection({ moduleId, ticketId, stamp }: {
  moduleId: string;
  ticketId: string;
  stamp: string;
}) {
  const conflict = usePadData().changes.useConflict(ticketId, stamp);
  const isLive = usePhoneData().connection.state === "live";
  const [retried, setRetried] = useState(false);
  // The board's own banner says that the Mac is away.
  if (conflict.read.status === "failed" && isLive) {
    return (
      <section className="conflict" aria-label="Merge conflict">
        <p className="p">
          Your Mac did not say whether a merge is waiting here. {conflict.read.message}{" "}
          <button
            type="button"
            className="inline"
            onClick={() => {
              setRetried(true);
              conflict.again();
            }}
          >
            Try again
          </button>
        </p>
      </section>
    );
  }
  if (conflict.read.status === "loading" && retried) {
    return <p className="conflict p mut" role="status">Asking your Mac about the merge…</p>;
  }
  if (conflict.read.status !== "ready" || !conflict.read.value) return null;
  return (
    <Conflict
      key={conflict.read.value.mergeId}
      moduleId={moduleId}
      ticketId={ticketId}
      conflict={conflict.read.value}
      current={conflict.current}
      problem={conflict.problem}
      onReadAgain={conflict.again}
    />
  );
}

function Conflict({ moduleId, ticketId, conflict, current, problem, onReadAgain }: {
  moduleId: string;
  ticketId: string;
  conflict: MergeConflict;
  current: boolean;
  /** Why the files could not be checked again. */
  problem: string | null;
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
      {problem && <p className="problem" role="alert">The files could not be checked. {problem}</p>}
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
        <button type="button" className="tool" disabled={locked || (!current && !problem)} onClick={onReadAgain}>
          {current || problem || locked ? "Check the files again" : "Checking the files…"}
        </button>
      </div>
    </section>
  );
}
