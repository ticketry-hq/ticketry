import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";

import { usePhoneData, type PhoneBoard, type PhoneTicket } from "../data/phoneData";
import { useLayoutWidth } from "../navigation/layoutWidth";
import { moduleInTrail, placeTicketId, samePlace, type Place } from "../navigation/navigationStack";
import { openModules, usePadRecord } from "../navigation/padRecord";
import { useForget } from "../navigation/screenMemory";
import { usePhoneNavigation } from "../navigation/usePhoneNavigation";
import { useShownHomes } from "../navigation/useShownHomes";
import { isIpad } from "../parts/device";
import { usePendingStarts } from "../parts/pendingStarts";
import { PhoneShellProvider, type PhoneShell, type SheetRequest } from "../parts/phoneShellContext";
import { clockTime } from "../parts/relativeTime";
import { useToast } from "../parts/toast";
import { createUnsentText } from "../parts/unsentText";
import { SheetHost, sheetApplies } from "../sheets/SheetHost";
import { useInertBehind } from "../sheets/useInertBehind";
import { AddMenu } from "./AddButton";
import { NarrowLayout, narrowPlace } from "./NarrowLayout";
import { SEARCH_QUERY } from "./SearchScreen";
import { useEscape } from "./useEscape";
import { useSearchShortcut } from "./useSearchShortcut";

const PadLayout = lazy(() =>
  import("../pad/shell/PadLayout").then((loaded) => ({ default: loaded.PadLayout })));

/**
 * The working app: what fits the window, at most one sheet over it, and the
 * message of the moment. What is open, half written and half answered lives
 * here, above the layouts, so changing between them keeps it.
 */
export function BoardShell({
  board: macBoard,
  greeting,
}: {
  board: PhoneBoard;
  greeting: string | null;
}) {
  const { actions, connection, macId, PadData } = usePhoneData();
  const { say, sayProblem, dismiss } = useToast();
  const width = useLayoutWidth();
  const [record, recordStore] = usePadRecord(macId);
  const [unsent] = useState(() => createUnsentText(macId));
  const [requestedSheet, setSheet] = useState<SheetRequest | null>(null);
  const { board, start } = usePendingStarts(macBoard, actions, unsent, sayProblem);
  const isNarrow = width === "narrow";
  const isPhone = isNarrow && !isIpad();
  // Loaded by the first window with room, and from then on kept behind the narrow screens.
  const keepsPad = useRef(false);
  if (!isNarrow) keepsPad.current = true;
  // One of the wide layouts waits for the window to widen again.
  const canShow = !!requestedSheet && sheetApplies(board, requestedSheet)
    && !(isNarrow && requestedSheet.kind === "panel");
  const sheet = canShow ? requestedSheet : null;
  const forget = useForget();

  const leaveScreen = useCallback(() => {
    setSheet(null);
    dismiss();
  }, [dismiss]);
  // A phone has no tab for a module the Mac hides. An iPad may keep one of its own.
  const phoneHomes = useMemo(
    () => isPhone ? new Set([...board.modules, ...openModules(board, record)].map(({ id }) => id)) : null,
    [isPhone, board, record],
  );
  const navigation = useShownHomes(
    usePhoneNavigation(leaveScreen), phoneHomes, connection.state === "live",
  );
  const { place } = navigation.state;
  const placeNow = useRef(place);
  placeNow.current = place;

  const [frame, setFrame] = useState<HTMLDivElement | null>(null);
  const stage = useRef<HTMLDivElement>(null);
  const rememberOpener = useInertBehind(stage, sheet !== null);
  const sheetNow = useRef(sheet);
  sheetNow.current = sheet;

  const showSheet = useCallback(
    (next: SheetRequest) => {
      if (!sheetNow.current) rememberOpener();
      // An empty draft goes to the module being looked at, not to the last one chosen.
      if (next.kind === "idea" && !unsent.read().idea.name) {
        unsent.update(({ idea }) => ({ idea: { ...idea, moduleId: null } }));
      }
      // A phone's own button moves the draft along. An iPad shows two modules' buttons at a glance,
      // and there a start whose answer was lost would be asked of the next module as a second agent.
      if (next.kind === "conversation" && ((isPhone && next.moduleId) || !unsent.read().conversation.text)) {
        const moduleId = next.moduleId ?? null;
        unsent.update(({ conversation }) => ({ conversation: { ...conversation, moduleId } }));
      }
      setSheet(next);
    },
    [rememberOpener, unsent, isPhone],
  );
  const dismissSheet = useCallback(() => {
    const { idea, conversation } = unsent.read();
    const drafts: Partial<Record<SheetRequest["kind"], string>> = {
      idea: idea.name,
      conversation: conversation.text,
    };
    const draftStays = sheetNow.current && drafts[sheetNow.current.kind]?.trim();
    setSheet(null);
    if (draftStays) say("Draft kept");
  }, [say, unsent]);

  const { open: openPlace, back, selectModule, goHome } = navigation;
  const open = useCallback(
    (next: Place, options?: { replace?: boolean }) => {
      leaveScreen();
      if (next.screen === "search") forget(SEARCH_QUERY);
      openPlace(next, options);
    },
    [leaveScreen, forget, openPlace],
  );

  const standing = useCallback(() => {
    const [from, over] = [placeNow.current, sheetNow.current];
    return () => samePlace(placeNow.current, from) && sheetNow.current === over;
  }, []);

  /** Narrow, Now and a module's changes show as home, and a tab chosen there leaves them. */
  const chooseTab = useCallback(
    (moduleId: string | null) => {
      const shown = isNarrow ? narrowPlace(board, placeNow.current) : placeNow.current;
      const isShownAsHome = shown.screen === "home" && placeNow.current.screen !== "home";
      if (!isShownAsHome) selectModule(moduleId);
      else if (shown.moduleId !== moduleId) goHome(moduleId);
    },
    [board, isNarrow, selectModule, goHome],
  );

  const goBack = useCallback(() => {
    leaveScreen();
    back();
  }, [leaveScreen, back]);

  const startGroup = useCallback(
    async (ticket: PhoneTicket, count: number) => {
      say(count === 1 ? "Starting its sub-ticket" : `Starting the first of ${count} sub-tickets`);
      const result = await actions.startGroup({ ticketId: ticket.id });
      if (result.ok) return;
      sayProblem(`${ticket.key}: ${result.message}`, () => void startGroup(ticket, count));
    },
    [actions, say, sayProblem],
  );

  const onAgentOf = place.screen === "agent" ? placeTicketId(place) : null;
  const shell = useMemo<PhoneShell>(
    () => ({
      board,
      locked: connection.state === "offline",
      width,
      openModules: openModules(board, record),
      unsent,
      open,
      back: goBack,
      leave: (gone) => {
        if (samePlace(placeNow.current, gone)) goBack();
      },
      standing,
      selectModule: chooseTab,
      goHome,
      showSheet,
      closeSheet: () => setSheet(null),
      dismissSheet,
      say,
      sayProblem,
      start: (input) => {
        start(input);
        // On the agent's own screen the chat already says so.
        if (onAgentOf === input.ticket.id) return;
        const { id, key } = input.ticket;
        say(input.how === "mac" ? "Moved. Starting agent" : `Starting ${key}`, {
          label: "Open",
          run: () => open({ screen: "agent", ticketId: id }),
        });
      },
      startGroup: (ticket, count) => void startGroup(ticket, count),
    }),
    [board, connection.state, width, record, unsent, open, goBack, standing, chooseTab, goHome, showSheet,
      dismissSheet, say, sayProblem, start, startGroup, onAgentOf],
  );

  useEscape(
    () => (sheetNow.current ? dismissSheet() : shell.back()),
    () => sheetNow.current !== null,
  );
  useSearchShortcut(isNarrow && isIpad(), () => {
    if (placeNow.current.screen !== "search") open({ screen: "search" });
  });
  useEffect(() => {
    if (greeting) say(greeting);
  }, [greeting, say]);

  return (
    <PhoneShellProvider value={shell}>
      <div className={isNarrow ? "phone" : `phone pad ${width}`} ref={setFrame}>
        <div className="stage" ref={stage}>
          {connection.state === "offline" && (
            <div className="banner" role="status">
              Mac offline. Read only, from {clockTime(connection.since)}
            </div>
          )}
          {isNarrow && <NarrowLayout place={place} />}
          {keepsPad.current && (
            <Suspense fallback={isNarrow ? null : <main className="screen" />}>
              <PadData>
                <PadLayout
                  active={!isNarrow}
                  navigation={navigation}
                  record={record}
                  recordStore={recordStore}
                  panel={sheet?.kind === "panel" ? sheet.panel : null}
                  panelPlace={frame}
                />
              </PadData>
            </Suspense>
          )}
        </div>
        {sheet?.kind === "add" && <AddMenu />}
        {sheet && (
          <SheetHost
            key={sheet.kind}
            board={board}
            sheet={sheet}
            moduleInView={moduleInTrail(navigation.state)}
          />
        )}
      </div>
    </PhoneShellProvider>
  );
}
