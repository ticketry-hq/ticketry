import type { ReactNode } from "react";

import { FoldIcon } from "../../parts/icons";
import { readableColor } from "../../parts/readableColor";
import { WaitingCount } from "./WaitingCount";

/** One foldable part of the left column. Folded, it still says how many wait inside. */
export function ColumnGroup({
  name,
  color,
  count,
  waiting,
  folded,
  onFold,
  end,
  children,
}: {
  name: string;
  color?: string;
  count: number | string;
  waiting: number;
  folded: boolean;
  onFold: (folded: boolean) => void;
  /** A button beside the name. */
  end?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section aria-label={name} className="column-group">
      <div className="group-head">
        <button type="button" className="fold" aria-expanded={!folded} onClick={() => onFold(!folded)}>
          <FoldIcon />
          {color && <i style={{ background: readableColor(color) }} />}
          <span className="group-name">{name}</span>
          <small className="mut">{count}</small>
          {folded && <WaitingCount count={waiting} />}
        </button>
        {end}
      </div>
      {!folded && children}
    </section>
  );
}
