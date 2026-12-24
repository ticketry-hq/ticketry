import { useEffect, useRef } from "react";

/**
 * Escape steps out of one thing at a time: the sheet, then the box being typed
 * in, then the screen.
 */
export function useEscape(stepOut: () => void): void {
  const latest = useRef(stepOut);
  latest.current = stepOut;
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      const field = event.target;
      const typing = field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement;
      if (typing && !field.closest("[role=dialog]")) field.blur();
      else latest.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
