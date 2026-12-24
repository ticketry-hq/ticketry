import { useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";

import { usePhoneShell } from "../parts/phoneShellContext";

/** A panel over the bottom of the screen. The shell makes what is behind it inert. */
export function Sheet({
  label,
  focusFirst,
  children,
}: {
  label: string;
  /** What to type into straight away; otherwise the sheet itself takes focus. */
  focusFirst?: RefObject<HTMLElement>;
  children: ReactNode;
}) {
  const { dismissSheet } = usePhoneShell();
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    (focusFirst?.current ?? panel.current)?.focus({ preventScroll: true });
  }, [focusFirst]);
  return (
    <>
      <button type="button" className="shade" aria-label="Close" tabIndex={-1} onClick={dismissSheet} />
      <div ref={panel} className="sheet" role="dialog" aria-modal="true" aria-label={label} tabIndex={-1}>
        {children}
      </div>
    </>
  );
}
