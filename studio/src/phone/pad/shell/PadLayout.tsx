import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import {
  isNowOpen,
  placeTicketId,
  samePlace,
  type Place,
} from "../../navigation/navigationStack";
import type { PadRecord, PadRecordStore } from "../../navigation/padRecord";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { PhoneShellProvider, usePhoneShell, type PhoneShell } from "../../parts/phoneShellContext";
import { ToastPlace } from "../../parts/toast";
import { useEscapeLayer } from "../../screens/useEscape";
import { useSearchShortcut } from "../../screens/useSearchShortcut";
import type { PadPanel } from "../padPanel";
import { PadPanelHost } from "../PadPanelHost";
import { LeftColumn } from "./LeftColumn";
import { moduleInView, placeModuleId } from "./moduleInView";
import { NoModules } from "./NoModules";
import { PadShellProvider, type PadShell } from "./padShellContext";
import { TopBar } from "./TopBar";
import { usePadShellActions } from "./usePadShellActions";
import { useRestoredPlace } from "./useRestoredPlace";
import { WorkArea } from "./WorkArea";
import "../pad.css";

const MODULES = { kind: "panel", panel: { part: "shell", name: "modules" } } as const;

/** The app in a window with room: module tabs, one module's list, and the one thing open from it. */
export function PadLayout({
  navigation,
  record,
  recordStore,
  panel,
  panelPlace,
}: {
  navigation: PhoneNavigation;
  record: PadRecord;
  recordStore: PadRecordStore;
  /** The open sheet, when it is one of these layouts' own. */
  panel: PadPanel | null;
  /** Beside the screens, which cannot be reached while a sheet is open. */
  panelPlace: HTMLElement | null;
}) {
  const phoneShell = usePhoneShell();
  const { board, width } = phoneShell;
  const { state } = navigation;
  const { place } = state;
  const moduleId = moduleInView(board, record, state);
  const nowOpen = isNowOpen(state);

  const [lastTabs] = useState(() => new Map<string, Place>());
  const actions = usePadShellActions({ navigation, record, recordStore, lastTabs });

  // From the first look on, this iPad's open modules are its own.
  useEffect(() => {
    if (!record.open) recordStore.update(({ open }) => ({ open: open ?? board.modules.map(({ id }) => id) }));
  }, [record.open, recordStore, board.modules]);

  useRememberedPlaces({ place, moduleId, nowOpen, recordStore, lastTabs });

  useRestoredPlace({ state, go: navigation.go, moduleId, recordStore });

  const column = useColumn(width === "medium", record, recordStore);
  const { closeDrawer } = column;
  const search = useRef<HTMLInputElement>(null);
  const [searching, setSearching] = useState(false);
  const [searches, setSearches] = useState(0);

  const pad = useMemo<PadShell>(
    () => ({
      ...actions,
      moduleId,
      place,
      nowOpen,
      record,
      recordStore,
      pick(next) {
        actions.pick(next);
        closeDrawer();
      },
      toggleNow() {
        actions.toggleNow();
        if (nowOpen) closeDrawer();
        else if (width === "medium") column.show();
      },
      toggleColumn: column.toggle,
      searchModule() {
        if (!moduleId) return phoneShell.showSheet(MODULES);
        if (nowOpen) actions.toggleNow();
        column.show();
        setSearching(true);
        setSearches((count) => count + 1);
      },
    }),
    [actions, moduleId, place, nowOpen, record, recordStore, closeDrawer, column, width, phoneShell],
  );
  useSearchShortcut(true, pad.searchModule);

  // The box may be drawn several steps later, when the way out of Now goes through the browser.
  const searched = useRef(0);
  useEffect(() => {
    if (searched.current === searches || !search.current) return;
    searched.current = searches;
    search.current.focus();
  });

  // “Next” after an answer replaces the screen on a phone. Here it is a round through Now.
  const shell = useMemo<PhoneShell>(
    () => ({
      ...phoneShell,
      open: (next, options) => (options?.replace ? actions.visitNext(next) : phoneShell.open(next, options)),
      // The iPad's own start sheet has the Mac's choices.
      showSheet: (sheet) => phoneShell.showSheet(sheet.kind === "start"
        ? { kind: "panel", panel: { part: "ticket", name: "start", ticketId: sheet.ticketId } }
        : sheet),
    }),
    [phoneShell, actions],
  );

  const showColumn = moduleId !== null || nowOpen;
  return (
    <PhoneShellProvider value={shell}>
      <PadShellProvider value={pad}>
        <TopBar columnButton={column.button} columnShown={showColumn && column.shown} hasColumn={showColumn} />
        <div className="pad-body">
          {showColumn && (column.shown || (nowOpen && width === "wide")) && (
            <>
              {width === "medium" && (
                <button
                  type="button"
                  className="shade column-shade"
                  aria-label="Close the list"
                  tabIndex={-1}
                  onClick={column.closeDrawer}
                />
              )}
              <LeftColumn
                isDrawer={width === "medium"}
                search={search}
                searching={searching}
                onSearching={setSearching}
              />
            </>
          )}
          <div className="pane-frame" {...(column.isDrawerOpen ? { inert: "" } : {})}>
            {showColumn ? <WorkArea state={state} /> : <NoModules />}
          </div>
        </div>
        <ToastPlace at="dock" />
        {panel && panelPlace
          && createPortal(<PadPanelHost key={`${panel.part}:${panel.name}`} panel={panel} />, panelPlace)}
      </PadShellProvider>
    </PhoneShellProvider>
  );
}

/** Each module's last place, kept after a restart, and each ticket's last tab, for as long as the page. */
function useRememberedPlaces({
  place,
  moduleId,
  nowOpen,
  recordStore,
  lastTabs,
}: {
  place: Place;
  moduleId: string | null;
  nowOpen: boolean;
  recordStore: PadRecordStore;
  lastTabs: Map<string, Place>;
}) {
  const { board } = usePhoneShell();
  useEffect(() => {
    const ticketId = placeTicketId(place);
    if (ticketId && place.screen !== "changes") lastTabs.set(ticketId, place);
  }, [place, lastTabs]);

  const own = placeModuleId(board, place);
  useEffect(() => {
    // Now is a visit: it changes no module's place.
    // All and Search are the phone's own, and belong to no module.
    if (!moduleId || nowOpen || own !== moduleId) return;
    const { places, lastModule } = recordStore.read();
    const { [moduleId]: before, ...others } = places;
    const next = place.screen === "home" ? null : place;
    if (lastModule === moduleId && (next ? before && samePlace(before, next) : !before)) return;
    recordStore.update(() => ({
      lastModule: moduleId,
      places: next ? { ...others, [moduleId]: next } : others,
    }));
  }, [place, own, moduleId, nowOpen, recordStore]);
}

/** Beside the work area the column stays until it is hidden; over it, only until something is chosen. */
function useColumn(isDrawer: boolean, record: PadRecord, recordStore: PadRecordStore) {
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
