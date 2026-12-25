import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { PadRecord, PadRecordStore } from "../../navigation/padRecord";
import { useEscapeLayer } from "../../screens/useEscape";

/** Beside the work area the column stays until it is hidden; over it, only until something is chosen. */
export function useColumn(isDrawer: boolean, record: PadRecord, recordStore: PadRecordStore) {
  const [drawerOpen, setDrawerOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const isDrawerOpen = isDrawer && drawerOpen;
  const shown = isDrawer ? drawerOpen : !record.columnHidden;

  const closeDrawer = useCallback(() => setDrawerOpen(false), []);
  useEscapeLayer(isDrawerOpen, closeDrawer);

  // Focus goes back to the button also after a choice, whose own screen asks for it first.
  useEffect(() => {
    if (!isDrawerOpen) return;
    return () => void requestAnimationFrame(() => {
      // In a widened window the list only moved, with whoever is typing in it.
      if (!document.activeElement?.closest("aside")) button.current?.focus({ preventScroll: true });
    });
  }, [isDrawerOpen]);

  return useMemo(() => {
    const setShown = (next: boolean) => {
      if (isDrawer) setDrawerOpen(next);
      else recordStore.update(() => ({ columnHidden: !next }));
    };
    return {
      button,
      shown,
      isDrawerOpen,
      closeDrawer,
      show: () => setShown(true),
      toggle: () => setShown(!shown),
    };
  }, [isDrawer, shown, isDrawerOpen, closeDrawer, recordStore]);
}
