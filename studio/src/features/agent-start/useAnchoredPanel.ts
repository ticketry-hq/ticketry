import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";

const GAP = 4;
const EDGE = 8;

/**
 * A panel hung under its button. Fixed, so no scroll area clips it, kept
 * inside the window, and closed by a press outside.
 */
export function useAnchoredPanel<Panel extends HTMLElement>(
  open: boolean, trigger: RefObject<HTMLElement>, onDismiss: () => void,
): { readonly panel: RefObject<Panel>; readonly style: CSSProperties } {
  const panel = useRef<Panel>(null);
  const [style, setStyle] = useState<CSSProperties>({ visibility: "hidden" });
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;

  useLayoutEffect(() => {
    if (!open) return;
    const place = () => {
      const anchor = trigger.current?.getBoundingClientRect();
      if (!anchor) return;
      const top = anchor.bottom + GAP;
      const width = panel.current?.offsetWidth ?? 0;
      setStyle({
        top,
        left: Math.max(EDGE, Math.min(anchor.left, window.innerWidth - width - EDGE)),
        maxHeight: Math.max(160, window.innerHeight - top - EDGE),
      });
    };
    place();
    window.addEventListener("resize", place);
    // Passive: this only moves the panel.
    window.addEventListener("scroll", place, { capture: true, passive: true });
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [open, trigger]);

  useEffect(() => {
    if (!open) return;
    const pressed = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!panel.current?.contains(target) && !trigger.current?.contains(target)) dismiss.current();
    };
    document.addEventListener("mousedown", pressed);
    return () => document.removeEventListener("mousedown", pressed);
  }, [open, trigger]);

  return { panel, style };
}
