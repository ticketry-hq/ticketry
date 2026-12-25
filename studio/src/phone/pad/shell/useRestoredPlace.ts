import { useCallback, useEffect, useRef } from "react";

import { usePhoneData } from "../../data/phoneData";
import {
  homeAt,
  inModule,
  samePlace,
  type NavigationState,
  type Place,
} from "../../navigation/navigationStack";
import type { PadRecordStore } from "../../navigation/padRecord";
import { useMemoryOfScreens } from "../../navigation/screenMemory";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { searchTickets } from "../../parts/ticketSearch";
import { SEARCH_QUERY } from "../../screens/SearchScreen";
import { moduleSearchKey } from "./moduleSearch";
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
  showColumn,
}: Pick<PhoneNavigation, "go"> & {
  state: NavigationState;
  moduleId: string | null;
  recordStore: PadRecordStore;
  showColumn: () => void;
}): void {
  const { board, say } = usePhoneShell();
  const isLive = usePhoneData().connection.state === "live";
  const restored = useRef<Place | null>(place);
  const arrivedAt = useRef(place);
  const showHits = useSearchInColumn(showColumn);

  const isElsewhere = isNarrowOnly(place);
  useEffect(() => {
    if (!isElsewhere) return;
    if (!moduleId) {
      if (place.screen !== "home") go(() => homeAt(null));
      return;
    }
    if (place === arrivedAt.current) {
      const { places, steps } = recordStore.read();
      const last = places[moduleId] ?? null;
      restored.current = last;
      go(() => inModule(moduleId, last, steps[moduleId]));
      return;
    }
    // Reached by going back, so what was just left must not open again.
    if (place.screen === "search") showHits(moduleId);
    go(() => inModule(moduleId, null));
  }, [isElsewhere, moduleId, go, recordStore, place, showHits]);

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

/** The phone's search goes on in the module's own list, when that has hits for it. */
function useSearchInColumn(showColumn: () => void) {
  const { board } = usePhoneShell();
  const memory = useMemoryOfScreens();
  const latest = useRef({ board, showColumn });
  latest.current = { board, showColumn };
  return useCallback((moduleId: string) => {
    const query = memory.get(SEARCH_QUERY);
    if (typeof query !== "string" || !query.trim()) return;
    const { board: { tickets }, showColumn: show } = latest.current;
    const hits = searchTickets(tickets.filter((ticket) => ticket.moduleId === moduleId), query);
    if (hits.similarOnly || !hits.tickets.length) return;
    memory.set(moduleSearchKey(moduleId), query);
    show();
  }, [memory]);
}
