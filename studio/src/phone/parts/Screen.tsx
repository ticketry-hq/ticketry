import { useLayoutEffect, useRef, type ReactNode } from "react";

import { useRememberedScroll } from "../navigation/screenMemory";

/**
 * The scrolling middle of a screen. Takes focus when it opens, so arrow keys
 * scroll it and a screen reader starts at its top instead of nowhere.
 */
export function Screen({
  place,
  ready,
  className,
  children,
}: {
  /** The {@link placeKey} its scroll position is remembered under. */
  place: string;
  ready?: boolean;
  className?: string;
  children: ReactNode;
}) {
  const scroller = useRef<HTMLElement>(null);
  const rememberScroll = useRememberedScroll(scroller, place, ready);
  useFocusOnOpen(scroller);
  return (
    <main
      ref={scroller}
      tabIndex={-1}
      className={className ? `screen ${className}` : "screen"}
      onScroll={rememberScroll}
    >
      {children}
    </main>
  );
}

export function useFocusOnOpen(target: React.RefObject<HTMLElement>): void {
  useLayoutEffect(() => {
    const element = target.current;
    if (element && !element.contains(document.activeElement)) element.focus({ preventScroll: true });
  }, [target]);
}
