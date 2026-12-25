import { useEffect } from "react";

import { isNowOpen, type Place } from "../../navigation/navigationStack";
import type { PadRecord, PadRecordStore } from "../../navigation/padRecord";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { useRememberedPlaces } from "./useRememberedPlaces";
import { useRestoredPlace } from "./useRestoredPlace";

/**
 * Reads and writes this iPad's record while the window has room. In a narrow
 * one the phone's screens are in charge, so this is then not there at all.
 */
export function PadMemory({
  navigation: { state, go },
  moduleId,
  record,
  recordStore,
  lastTabs,
  showColumn,
  closeDrawer,
}: {
  navigation: PhoneNavigation;
  moduleId: string | null;
  record: PadRecord;
  recordStore: PadRecordStore;
  lastTabs: Map<string, Place>;
  showColumn: () => void;
  closeDrawer: () => void;
}): null {
  const { board } = usePhoneShell();

  // From the first look on, this iPad's open modules are its own.
  useEffect(() => {
    if (!record.open) recordStore.update(({ open }) => ({ open: open ?? board.modules.map(({ id }) => id) }));
  }, [record.open, recordStore, board.modules]);

  useRememberedPlaces({ state, moduleId, nowOpen: isNowOpen(state), recordStore, lastTabs });
  useRestoredPlace({ state, go, moduleId, recordStore, showColumn });

  // A window that narrows and widens again starts without the list over what is open.
  useEffect(() => closeDrawer, [closeDrawer]);
  return null;
}
