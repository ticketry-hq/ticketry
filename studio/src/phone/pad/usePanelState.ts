import { createContext, useCallback, useContext } from "react";

import { useRemembered } from "../navigation/screenMemory";
import type { PadPanel } from "./padPanel";

/** The open sheet as it was asked for: another request is another sheet. */
export const PanelContext = createContext<PadPanel | null>(null);

/**
 * `useState` of a sheet that waits while the window is too narrow for it. It
 * comes back as it was; asked for again, it starts afresh.
 */
export function usePanelState<T>(name: string, initial: T): [T, (value: T) => void] {
  const panel = useContext(PanelContext);
  const [kept, keep] = useRemembered<{ panel: PadPanel | null; value: T } | null>(`panel:${name}`, null);
  const set = useCallback((value: T) => keep({ panel, value }), [keep, panel]);
  return [kept && kept.panel === panel ? kept.value : initial, set];
}
