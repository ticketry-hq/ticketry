import { useEffect } from "react";

import {
  placeKey,
  placeTicketId,
  samePlace,
  stepsBefore,
  type NavigationState,
  type Place,
} from "../../navigation/navigationStack";
import { withPlace, type PadRecordStore } from "../../navigation/padRecord";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { placeModuleId } from "./moduleInView";

const keyOf = (places: readonly Place[]) => places.map(placeKey).join(" ");

/** Each module's last place, kept after a restart, and each ticket's last tab, for as long as the page. */
export function useRememberedPlaces({
  state,
  moduleId,
  nowOpen,
  recordStore,
  lastTabs,
}: {
  state: NavigationState;
  moduleId: string | null;
  nowOpen: boolean;
  recordStore: PadRecordStore;
  lastTabs: Map<string, Place>;
}): void {
  const { board } = usePhoneShell();
  const { place } = state;
  useEffect(() => {
    const ticketId = placeTicketId(place);
    if (ticketId && place.screen !== "changes") lastTabs.set(ticketId, place);
  }, [place, lastTabs]);

  const own = placeModuleId(board, place);
  useEffect(() => {
    // Now is a visit: it changes no module's place.
    // All and Search are the phone's own, and belong to no module.
    if (!moduleId || nowOpen || own !== moduleId) return;
    const { places, steps, lastModule } = recordStore.read();
    const before = places[moduleId];
    const next = place.screen === "home" ? null : place;
    const way = next ? stepsBefore(state) : [];
    const isSame = next ? before && samePlace(before, next) && keyOf(steps[moduleId] ?? []) === keyOf(way) : !before;
    if (lastModule === moduleId && isSame) return;
    recordStore.update((record) => withPlace(record, moduleId, next, way));
  }, [state, place, own, moduleId, nowOpen, recordStore]);
}
