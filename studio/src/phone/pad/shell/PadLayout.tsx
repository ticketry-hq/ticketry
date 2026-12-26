import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { isNowOpen, type Place } from "../../navigation/navigationStack";
import type { PadRecord, PadRecordStore } from "../../navigation/padRecord";
import type { PhoneNavigation } from "../../navigation/usePhoneNavigation";
import { PhoneShellProvider, usePhoneShell, type PhoneShell } from "../../parts/phoneShellContext";
import { ToastPlace } from "../../parts/toast";
import { useSearchShortcut } from "../../screens/useSearchShortcut";
import type { PadPanel } from "../padPanel";
import { PadPanelHost } from "../PadPanelHost";
import { LeftColumn } from "./LeftColumn";
import { moduleInView } from "./moduleInView";
import { NoModules } from "./NoModules";
import { PadMemory } from "./PadMemory";
import { PadShellProvider, type PadShell } from "./padShellContext";
import { TopBar } from "./TopBar";
import { useColumn } from "./useColumn";
import { usePadShellActions } from "./usePadShellActions";
import { WorkArea } from "./WorkArea";
import "../pad.css";

const MODULES = { kind: "panel", panel: { part: "shell", name: "modules" } } as const;

/**
 * The app in a window with room: module tabs, one module's list, and the one
 * thing open from it. Narrowed, it stays behind the phone's screens with
 * nothing in it but the open designs, which lose their place when they leave
 * the page.
 */
export function PadLayout({
  active,
  navigation,
  record,
  recordStore,
  panel,
  panelPlace,
}: {
  /** The window has room for it. */
  active: boolean;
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
  useSearchShortcut(active, pad.searchModule);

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

  const hasColumn = moduleId !== null || nowOpen;
  // One opened from the phone's All or Search shows also when no module is open here.
  const hasWork = hasColumn || (place.screen !== "home" && place.screen !== "search");
  // A sheet covers the dock; this one closes modules without going away, so it has the message itself.
  const isModulesOpen = panel?.part === "shell";
  return (
    <PhoneShellProvider value={shell}>
      <PadShellProvider value={pad}>
        {active && (
          <PadMemory
            navigation={navigation}
            moduleId={moduleId}
            record={record}
            recordStore={recordStore}
            lastTabs={lastTabs}
            showColumn={column.show}
            closeDrawer={closeDrawer}
          />
        )}
        {active && (
          <TopBar columnButton={column.button} columnShown={hasColumn && column.shown} hasColumn={hasColumn} />
        )}
        <div className={active ? "pad-body" : "pad-body put-away"} {...(!active && { inert: "", "aria-hidden": true })}>
          {active && hasColumn && (column.shown || (nowOpen && width === "wide")) && (
            <>
              {width === "medium" && (
                <button
                  type="button"
                  className="shade column-shade"
                  aria-label="Close the list"
                  tabIndex={-1}
                  onClick={closeDrawer}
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
            {hasWork || !active ? <WorkArea state={active ? state : null} /> : <NoModules />}
          </div>
        </div>
        {active && !isModulesOpen && <ToastPlace at="dock" />}
        {panel && panelPlace
          && createPortal(<PadPanelHost key={`${panel.part}:${panel.name}`} panel={panel} />, panelPlace)}
      </PadShellProvider>
    </PhoneShellProvider>
  );
}
