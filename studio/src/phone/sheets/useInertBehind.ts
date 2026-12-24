import { useCallback, useLayoutEffect, useRef, type RefObject } from "react";

/**
 * While a sheet is open, nothing behind it can be tapped, focused or read out.
 * When it closes, focus returns to what opened it.
 *
 * Both live here, above the sheet: focus can only return once `inert` is off,
 * and a sheet's own cleanup would run before that.
 */
export function useInertBehind(behind: RefObject<HTMLElement>, open: boolean) {
  const opener = useRef<Element | null>(null);

  /** Call before opening, while the opener still has focus. */
  const rememberOpener = useCallback(() => {
    opener.current = document.activeElement;
  }, []);

  useLayoutEffect(() => {
    const element = behind.current;
    if (!open || !element) return;
    element.setAttribute("inert", "");
    return () => {
      element.removeAttribute("inert");
      // Safari does not focus a tapped button; the screen itself is the next best place.
      const target =
        opener.current instanceof HTMLElement &&
        opener.current.isConnected &&
        opener.current !== document.body
          ? opener.current
          : element.querySelector<HTMLElement>("main");
      target?.focus({ preventScroll: true });
    };
  }, [behind, open]);

  return rememberOpener;
}
