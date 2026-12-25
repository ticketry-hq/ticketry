import { useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";

import { submitOnCommandReturn } from "../parts/commandReturn";
import { usePhoneShell } from "../parts/phoneShellContext";

/** A panel over the bottom of the screen. The shell makes what is behind it inert. */
export function Sheet({
  label,
  focusFirst,
  className,
  children,
}: {
  label: string;
  className?: string;
  /** What to type into straight away; otherwise the sheet itself takes focus. */
  focusFirst?: RefObject<HTMLElement>;
  children: ReactNode;
}) {
  const { dismissSheet } = usePhoneShell();
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    (focusFirst?.current ?? panel.current)?.focus({ preventScroll: true });
  }, [focusFirst]);
  // A pressed button is often switched off while its request runs. It then loses the focus, at once or later.
  useLayoutEffect(() => {
    const at = document.activeElement;
    if (at === document.body || at?.matches(":disabled")) panel.current?.focus({ preventScroll: true });
  });
  return (
    <>
      <button type="button" className="shade" aria-label="Close" tabIndex={-1} onClick={dismissSheet} />
      <div
        ref={panel}
        className={className ? `sheet ${className}` : "sheet"}
        role="dialog"
        aria-modal="true"
        aria-label={label}
        tabIndex={-1}
        onKeyDown={submitOnCommandReturn}
      >
        {children}
      </div>
    </>
  );
}
