import { useEffect, useRef } from "react";

/** What lies over the screen without being a sheet, such as the sliding column. The last one opened is on top. */
const layers: (() => void)[] = [];

/** While `open`, Escape closes this before it steps out of the screen. */
export function useEscapeLayer(open: boolean, close: () => void): void {
  const latest = useRef(close);
  latest.current = close;
  useEffect(() => {
    if (!open) return;
    const layer = () => latest.current();
    layers.push(layer);
    return () => void layers.splice(layers.indexOf(layer), 1);
  }, [open]);
}

/**
 * Escape steps out of one thing at a time: the sheet, then the box being typed
 * in, then what lies over the screen, then the screen.
 */
export function useEscape(stepOut: () => void, isSheetOpen: () => boolean = () => false): void {
  const latest = useRef({ stepOut, isSheetOpen });
  latest.current = { stepOut, isSheetOpen };
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing || event.defaultPrevented) return;
      const field = event.target;
      const typing = field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement;
      const layer = latest.current.isSheetOpen() ? undefined : layers.at(-1);
      if (typing && !field.closest("[role=dialog]")) field.blur();
      else if (layer) layer();
      else latest.current.stepOut();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
