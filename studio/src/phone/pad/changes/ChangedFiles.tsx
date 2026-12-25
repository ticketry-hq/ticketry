import { useState } from "react";

import { changedFileBadge } from "../../../features/agents/worktrees/changes/changedFileBadge";
import { fileName } from "../../../features/agents/worktrees/changes/changedFileTree";
import { FoldIcon } from "../../parts/icons";
import type { ChangedFile, CheckoutChanges } from "../data/changes/changesData";

const count = (files: number) => (files === 1 ? "1 changed file" : `${files} changed files`);

/** Every changed file with its folders and counts. Where room is short, one button that unfolds. */
export function ChangedFiles({ changes, open, folds, onChoose }: {
  changes: CheckoutChanges;
  open: string | undefined;
  folds: boolean;
  onChoose: (path: string) => void;
}) {
  const [unfolded, setUnfolded] = useState(false);
  const { files, insertions, deletions, truncated } = changes;
  const total = truncated ? `More than ${files.length} changed files` : count(files.length);
  const list = (
    <ul className="changed-files" aria-label="Changed files">
      {files.map((file) => (
        <li key={file.path}>
          <button
            type="button"
            aria-current={file.path === open || undefined}
            aria-label={`${file.path}, ${changedFileBadge(file.status).label.toLowerCase()}${spokenCounts(file)}`}
            onClick={() => {
              setUnfolded(false);
              onChoose(file.path);
            }}
          >
            <i className={`letter ${file.status}`} aria-hidden="true">{changedFileBadge(file.status).letter}</i>
            <span className="grow">
              <b>{fileName(file.path)}</b>
              <small>{file.path.slice(0, -fileName(file.path).length)}</small>
            </span>
            <Counts {...file} />
          </button>
        </li>
      ))}
    </ul>
  );
  const heading = <>{total} <Counts insertions={insertions} deletions={deletions} /></>;
  if (!folds) {
    return (
      <>
        <h2 className="file-total">{heading}</h2>
        {list}
      </>
    );
  }
  return (
    <>
      <button type="button" className="file-total" aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)}>
        <FoldIcon />
        {heading}
      </button>
      {unfolded && list}
    </>
  );
}

const spokenCounts = ({ insertions, deletions }: ChangedFile) =>
  insertions === null || deletions === null ? "" : `, ${insertions} added, ${deletions} removed`;

export function Counts({ insertions, deletions }: Pick<ChangedFile, "insertions" | "deletions">) {
  if (insertions === null || deletions === null) return null;
  return (
    <span className="line-counts" aria-hidden="true">
      <span className="added">+{insertions}</span> <span className="removed">−{deletions}</span>
    </span>
  );
}
