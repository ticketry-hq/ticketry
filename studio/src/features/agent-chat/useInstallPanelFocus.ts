import { useLayoutEffect, useRef, type FocusEvent, type RefObject } from "react";

/**
 * The install panel's focus rules. Download, Cancel and Resume are one
 * element, so the keyboard stays on it by itself. When the focused button
 * goes away (Cancel during verifying, Finish installing), focus moves to the
 * status region; when a later state offers a main action (Retry,
 * Reinstall), focus moves on to it. Focus is moved only while it is in the
 * panel, never taken from elsewhere on the page.
 */
export function useInstallPanelFocus({
  stateName,
  statusRef,
  mainRef,
  hasMain,
}: {
  stateName: string | null;
  statusRef: RefObject<HTMLElement | null>;
  mainRef: RefObject<HTMLElement | null>;
  hasMain: boolean;
}): {
  onFocus: () => void;
  onBlur: (event: FocusEvent<HTMLElement>) => void;
} {
  const focusInside = useRef(false);
  const previous = useRef(stateName);
  useLayoutEffect(() => {
    if (previous.current === stateName) return;
    previous.current = stateName;
    if (!focusInside.current) return;
    const active = document.activeElement;
    const lost = active === null || active === document.body;
    const onStatus = active === statusRef.current;
    if (!lost && !onStatus) return;
    if (hasMain && mainRef.current) mainRef.current.focus();
    else if (lost) statusRef.current?.focus();
  }, [hasMain, mainRef, stateName, statusRef]);
  return {
    onFocus: () => {
      focusInside.current = true;
    },
    onBlur: (event) => {
      // A removed button blurs with no next target; that focus is still ours.
      const next = event.relatedTarget as Node | null;
      if (next && !event.currentTarget.contains(next)) focusInside.current = false;
    },
  };
}
