import { changedFileBadge } from "../../../features/agents/worktrees/changes/changedFileBadge";
import { FileDiffSurface } from "../../../features/agents/worktrees/changes/FileDiffSurface";
import { RawPatch } from "../../../features/agents/worktrees/changes/RawPatch";
import { placeKey } from "../../navigation/navigationStack";
import { useRemembered } from "../../navigation/screenMemory";
import { Screen } from "../../parts/Screen";
import type { ChangedFile, CheckoutRef, FileDiff } from "../data/changes/changesData";
import { usePadData } from "../data/padData";
import { Counts } from "./ChangedFiles";

/** Why the raw patch is shown where the readable diff was asked for. */
function onlyRaw({ binary, truncated }: FileDiff): string | null {
  if (binary) return "This is not a text file, so only the raw patch is shown.";
  return truncated ? "This change is too long to show whole. This is the first part, as a raw patch." : null;
}

export function FileDiffPane({ checkout, path, stamp, file }: {
  checkout: CheckoutRef;
  path: string;
  /** Changes with the checkout; the diff is read again then. */
  stamp: string;
  /** Absent when a finding points at a file that has no changes. */
  file: ChangedFile | undefined;
}) {
  const facts = file ? `${file.status}:${file.insertions}:${file.deletions}` : "";
  const diff = usePadData().changes.useDiff(checkout, path, `${stamp}|${facts}`);
  const [raw, setRaw] = useRemembered("raw-patch", false);
  const { read } = diff;
  const reason = read.status === "ready" ? onlyRaw(read.value) : null;
  return (
    <section className="diff-pane" aria-label={`Changes in ${path}`}>
      <div className="diff-head">
        <h2 className="mono grow">
          {path}
          {file?.previousPath && <small>was {file.previousPath}</small>}
        </h2>
        {file && <span className="mut">{changedFileBadge(file.status).label}</span>}
        {file && <Counts {...file} />}
        <button
          type="button"
          className="tool"
          aria-pressed={raw || reason !== null}
          disabled={reason !== null}
          onClick={() => setRaw(!raw)}
        >
          Raw patch
        </button>
      </div>
      <Screen
        place={placeKey({ screen: "changes", ...checkout, file: path })}
        ready={read.status === "ready"}
        className="diff"
      >
        {read.status === "loading" && <p className="p mut" role="status">Reading the file…</p>}
        {read.status === "failed" && (
          <p className="p">
            {file ? "This file did not load." : "This file has no changes here."} {file && read.message}{" "}
            {file && <button type="button" className="inline" onClick={diff.again}>Try again</button>}
          </p>
        )}
        {read.status === "ready" && (
          <>
            {reason && <p className="p mut">{reason}</p>}
            {!read.value.patch.trim()
              ? <p className="p mut">No lines changed in this file.</p>
              : raw || reason
                ? <RawPatch patch={read.value.patch} />
                : <FileDiffSurface patch={read.value.patch} />}
          </>
        )}
      </Screen>
    </section>
  );
}
