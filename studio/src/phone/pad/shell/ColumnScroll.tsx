import { useRef, type ReactNode } from "react";

import { useRememberedScroll } from "../../navigation/screenMemory";

/** The scrolling part of the left column. It never takes focus by itself. */
export function ColumnScroll({ id, children }: { id: string; children: ReactNode }) {
  const scroller = useRef<HTMLDivElement>(null);
  const rememberScroll = useRememberedScroll(scroller, `column:${id}`);
  return (
    <div className="column-scroll" ref={scroller} onScroll={rememberScroll}>
      {children}
    </div>
  );
}
