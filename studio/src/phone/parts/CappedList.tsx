import { Fragment, type ReactNode } from "react";

import { useRemembered } from "../navigation/screenMemory";

/** About four screens of rows; the board has states with a thousand tickets. */
const FIRST = 40;
const MORE = 100;

/** A list that draws only as far as the person asked, and remembers how far that was. */
export function CappedList<T extends { readonly id: string }>({
  id,
  items,
  first = FIRST,
  row,
}: {
  id: string;
  items: readonly T[];
  /** How many show before the person asks for more. */
  first?: number;
  row: (item: T) => ReactNode;
}) {
  const [shown, setShown] = useRemembered(`shown:${id}`, first);
  const left = items.length - shown;
  return (
    <>
      {items.slice(0, shown).map((item) => (
        <Fragment key={item.id}>{row(item)}</Fragment>
      ))}
      {left > 0 && (
        <button type="button" className="show-more" onClick={() => setShown(shown + MORE)}>
          Show more <span className="mut">{left} left</span>
        </button>
      )}
    </>
  );
}
