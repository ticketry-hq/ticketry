import { useEffect, useRef } from "react";

import { usePhoneData } from "../../data/phoneData";
import {
  homeAt,
  inModule,
  samePlace,
  type NavigationState,
  type Place,
} from "../../navigation/navigationStack";
import type { PadRecordStore } from "../../navigation/padRecord";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { placeExists } from "./moduleInView";

/** Nothing here draws the phone's All and Search, so a module takes their place. */
const isNarrowOnly = (place: Place) =>
  (place.screen === "home" && place.moduleId === null) || place.screen === "search";

/**
 * Opens the app where the person left it. What was open may be gone by then,
 * which only the Mac's own board can tell: the saved one is older, and holds
 * no conversations.
 */
export function useRestoredPlace({
  state: { place },
  go,
  moduleId,
  recordStore,
}: Pick<PhoneNavigation, "go"> & {
  state: NavigationState;
  moduleId: string | null;
  recordStore: PadRecordStore;
}): void {
  const { board, say } = usePhoneShell();
  const isLive = usePhoneData().connection.state === "live";
  const restored = useRef<Place | null>(place);

  const isElsewhere = isNarrowOnly(place);
  useEffect(() => {
    if (!isElsewhere) return;
    if (moduleId) {
      const last = recordStore.read().places[moduleId] ?? null;
      restored.current = last;
      go(() => inModule(moduleId, last));
    } else if (place.screen !== "home") {
      go(() => homeAt(null));
    }
  }, [isElsewhere, moduleId, go, recordStore, place.screen]);

  useEffect(() => {
    if (!restored.current || isElsewhere) return;
    const wasMoved = !samePlace(restored.current, place);
    if (!wasMoved && !isLive) return;
    restored.current = null;
    if (wasMoved || placeExists(board, place)) return;
    go(() => (moduleId ? inModule(moduleId, null) : homeAt(null)));
    say("What you had open here is gone.");
  }, [place, isElsewhere, isLive, board, moduleId, go, say]);
}
