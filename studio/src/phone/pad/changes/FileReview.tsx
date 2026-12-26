import { usePhoneShell } from "../../parts/phoneShellContext";
import type { CheckoutChanges, CheckoutRef, Fresh } from "../data/changes/changesData";
import { usePadShell } from "../shell/padShellContext";
import { ChangedFiles } from "./ChangedFiles";
import { standing } from "./ChangesHeader";
import { FileDiffPane } from "./FileDiffPane";

/** The changed files and the one that is open. `file` may be one a finding points at. */
export function FileReview({ checkout, changes, stamp, file }: {
  checkout: CheckoutRef;
  changes: Fresh<CheckoutChanges>;
  stamp: string;
  file: string | undefined;
}) {
  const { width } = usePhoneShell();
  const { showTab } = usePadShell();
  if (changes.read.status !== "ready") {
    return (
      <main className="screen" tabIndex={-1}>
        {changes.read.status === "loading"
          ? <p className="p mut" role="status">Reading the changes on your Mac…</p>
          : (
            <p className="p">
              The changes did not load. {changes.read.message}{" "}
              <button type="button" className="inline" onClick={changes.again}>Try again</button>
            </p>
          )}
      </main>
    );
  }
  const { value } = changes.read;
  if (value.unavailable) {
    return <main className="screen" tabIndex={-1}><p className="p">{value.unavailable}</p></main>;
  }
  const open = file ?? value.files[0]?.path;
  const choose = (path: string) => showTab({ screen: "changes", ...checkout, file: path });
  return (
    <div className={width === "wide" ? "file-review" : "file-review folded"}>
      <div className="file-column">
        <p className="standing">
          {standing(value) || "No commits of its own yet"}
          {value.comparedWith && <small>{value.comparedWith}</small>}
        </p>
        {changes.problem && <p className="standing problem">This may be out of date. {changes.problem}</p>}
        {value.files.length > 0 && (
          <ChangedFiles changes={value} open={open} folds={width !== "wide"} onChoose={choose} />
        )}
      </div>
      {open
        ? <FileDiffPane key={open} checkout={checkout} path={open} stamp={stamp} file={value.files.find(({ path }) => path === open)} />
        : <main className="screen" tabIndex={-1}><p className="p mut">No file has changed here.</p></main>}
    </div>
  );
}
