import { useSyncExternalStore } from "react";

/**
 * How much the app draws. The window's width alone decides, never the kind of
 * device: an iPad beside another app is as narrow as a phone.
 */
export type LayoutWidth =
  /** The phone app: one screen at a time. */
  | "narrow"
  /** The work area, with the left column sliding over it. */
  | "medium"
  /** Both side by side. */
  | "wide";

const MEDIUM = "(min-width: 700px)";
const WIDE = "(min-width: 1000px)";

/** Where the browser cannot say, the app is a phone. */
const matches = (query: string) => window.matchMedia?.(query)?.matches ?? false;

function layoutWidth(): LayoutWidth {
  if (matches(WIDE)) return "wide";
  return matches(MEDIUM) ? "medium" : "narrow";
}

function subscribe(changed: () => void): () => void {
  const queries = [MEDIUM, WIDE].map((query) => window.matchMedia?.(query));
  queries.forEach((query) => query?.addEventListener?.("change", changed));
  return () => queries.forEach((query) => query?.removeEventListener?.("change", changed));
}

export function useLayoutWidth(): LayoutWidth {
  return useSyncExternalStore(subscribe, layoutWidth);
}
