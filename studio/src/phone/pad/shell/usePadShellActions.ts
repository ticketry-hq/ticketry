import { useMemo, useRef } from "react";

import { usePhoneData } from "../../data/phoneData";
import { nowItems, isWaiting } from "../../parts/boardSelectors";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { subjectPlace } from "../../parts/runSubject";
import {
  closeNow,
  homeAt,
  inModule,
  isNowOpen,
  openNow,
  openPlace,
  pickInNow,
  showInstead,
  type NavigationState,
  type Place,
} from "../../navigation/navigationStack";
import { openModules, withModule, type PadRecord, type PadRecordStore } from "../../navigation/padRecord";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { moduleInView, placeExists } from "./moduleInView";
import type { PadShell } from "./padShellContext";

export type PadShellActions = Pick<
  PadShell,
  "selectModule" | "closeModule" | "openInModule" | "showTab" | "pick" | "ticketPlace" | "openTicket" | "openChanges" | "toggleNow"
> & {
  /** The next agent that waits, with the way back kept: answering is a round through Now. */
  visitNext(place: Place): void;
};

/** What the person can do with modules, rows and Now. All of it acts on the state as it is when called. */
export function usePadShellActions(options: {
  navigation: PhoneNavigation;
  record: PadRecord;
  recordStore: PadRecordStore;
  /** By ticket id: the tab used last while the app has been open. */
  lastTabs: ReadonlyMap<string, Place>;
}): PadShellActions {
  const shell = usePhoneShell();
  const isBoardKnown = usePhoneData().connection.state !== "connecting";
  const latest = useRef({ ...options, shell, isBoardKnown });
  latest.current = { ...options, shell, isBoardKnown };

  return useMemo((): PadShellActions => {
    const now = () => latest.current;
    const go = (step: (state: NavigationState) => NavigationState) => {
      now().shell.closeSheet();
      now().navigation.go(step);
    };

    /** The module where the person left it. */
    const moduleAsLeft = (moduleId: string): NavigationState => {
      const { board, say } = now().shell;
      const { places, steps } = now().recordStore.read();
      const place = places[moduleId] ?? null;
      const way = steps[moduleId] ?? [];
      // Before the Mac answers, the board may only be missing it.
      if (!place || !now().isBoardKnown) return inModule(moduleId, place, way);
      if (placeExists(board, place)) return inModule(moduleId, place, way.filter((step) => placeExists(board, step)));
      say("What you had open here is gone.");
      return inModule(moduleId, null);
    };

    const ticketPlace = (ticketId: string): Place => {
      const run = now().shell.board.runByTicket.get(ticketId);
      if (run && isWaiting(run)) return { screen: "agent", ticketId };
      return now().lastTabs.get(ticketId) ?? { screen: "ticket", ticketId };
    };

    const pick = (place: Place) =>
      go((state) => {
        if (isNowOpen(state)) return pickInNow(state, place);
        const moduleId = moduleInView(now().shell.board, now().record, state);
        return moduleId ? inModule(moduleId, place) : openPlace(state, place);
      });

    const openOne = (place: Place) => go((state) => openPlace(state, place));

    const firstWaiting = (): Place | null => {
      const { board } = now().shell;
      const item = nowItems(board, null).find(({ run }) => isWaiting(run));
      return item ? subjectPlace(item.subject) : null;
    };

    const openTab = (moduleId: string) => {
      const { recordStore, shell: { board } } = now();
      const isOpen = openModules(board, recordStore.read()).some(({ id }) => id === moduleId);
      if (!isOpen) recordStore.update((record) => withModule(board, record, moduleId, true));
    };

    return {
      selectModule(moduleId) {
        const { shell: { board }, navigation } = now();
        openTab(moduleId);
        const { state } = navigation;
        if (!isNowOpen(state) && moduleInView(board, now().record, state) === moduleId) {
          now().shell.closeSheet();
          return;
        }
        go(() => moduleAsLeft(moduleId));
      },

      openInModule(moduleId, place) {
        openTab(moduleId);
        go(() => inModule(moduleId, place));
      },

      closeModule(moduleId) {
        const { recordStore, shell: { board, say }, navigation, record } = now();
        const tabs = openModules(board, record);
        const at = tabs.findIndex(({ id }) => id === moduleId);
        const module = board.moduleById.get(moduleId);
        if (at < 0 || !module) return;
        const before = navigation.state;
        const wasInView = moduleInView(board, record, navigation.state) === moduleId;
        recordStore.update((current) => withModule(board, current, moduleId, false));
        if (wasInView) {
          const next = tabs[at + 1] ?? tabs[at - 1];
          go(() => (next ? moduleAsLeft(next.id) : homeAt(null)));
        }
        say(`Closed ${module.name}`, {
          label: "Undo",
          run: () => {
            // Only this closing: other modules may have been opened or closed since.
            recordStore.update((current) => withModule(now().shell.board, current, moduleId, true));
            if (wasInView) go(() => before);
          },
        });
      },

      showTab: (place) => go((state) => showInstead(state, place)),
      pick,
      ticketPlace,
      openTicket: (ticketId) => openOne(ticketPlace(ticketId)),
      openChanges: (changes) => openOne({ screen: "changes", ...changes }),
      toggleNow: () => go((state) => (isNowOpen(state) ? closeNow(state) : openNow(state, firstWaiting()))),
      visitNext: (place) => go((state) => openNow(state, place)),
    };
  }, []);
}
