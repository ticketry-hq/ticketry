import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { usePhoneData, type PhoneBoard, type PhoneTicket } from "../data/phoneData";
import { placeKey, samePlace, type Place } from "../navigation/navigationStack";
import { useForget } from "../navigation/screenMemory";
import { usePhoneNavigation } from "../navigation/usePhoneNavigation";
import { usePendingStarts } from "../parts/pendingStarts";
import { PhoneShellProvider, type PhoneShell, type SheetRequest } from "../parts/phoneShellContext";
import { clockTime } from "../parts/relativeTime";
import { useToast } from "../parts/toast";
import { createUnsentText } from "../parts/unsentText";
import { SheetHost, sheetApplies } from "../sheets/SheetHost";
import { useInertBehind } from "../sheets/useInertBehind";
import { AddButton, AddMenu } from "./AddButton";
import { AgentScreen } from "./agent/AgentScreen";
import { HomeScreen } from "./HomeScreen";
import { SEARCH_QUERY, SearchScreen } from "./SearchScreen";
import { TicketScreen } from "./TicketScreen";
import { useEscape } from "./useEscape";

/** The working app: one screen, at most one sheet over it, and the message of the moment. */
export function BoardShell({
  board: macBoard,
  greeting,
}: {
  board: PhoneBoard;
  greeting: string | null;
}) {
  const { actions, connection } = usePhoneData();
  const { say, sayProblem, dismiss } = useToast();
  const [unsent] = useState(createUnsentText);
  const [requestedSheet, setSheet] = useState<SheetRequest | null>(null);
  const { board, start } = usePendingStarts(macBoard, actions, sayProblem);
  const sheet = requestedSheet && sheetApplies(board, requestedSheet) ? requestedSheet : null;
  const forget = useForget();

  const leaveScreen = useCallback(() => {
    setSheet(null);
    dismiss();
  }, [dismiss]);
  const navigation = usePhoneNavigation(leaveScreen);
  const { place, trail } = navigation.state;
  const home = [...trail, place].reverse().find((step) => step.screen === "home");
  const moduleInView = home?.moduleId ?? null;
  const placeNow = useRef(place);
  placeNow.current = place;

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
      if (next.kind === "conversation" && (next.moduleId || !unsent.read().conversation.text)) {
        const moduleId = next.moduleId ?? null;
        unsent.update(({ conversation }) => ({ conversation: { ...conversation, moduleId } }));
      }
      setSheet(next);
    },
    [rememberOpener, unsent],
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

  const onAgentOf = place.screen === "agent" ? place.ticketId : null;
  const shell = useMemo<PhoneShell>(
    () => ({
      board,
      locked: connection.state === "offline",
      unsent,
      open,
      back: goBack,
      leave: (gone) => {
        if (samePlace(placeNow.current, gone)) goBack();
      },
      selectModule,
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
    [board, connection.state, unsent, open, goBack, selectModule, goHome, showSheet,
      dismissSheet, say, sayProblem, start, startGroup, onAgentOf],
  );

  useEscape(() => (sheetNow.current ? dismissSheet() : shell.back()));
  useEffect(() => {
    if (greeting) say(greeting);
  }, [greeting, say]);

  return (
    <PhoneShellProvider value={shell}>
      <div className="phone">
        <div className="stage" ref={stage}>
          {connection.state === "offline" && (
            <div className="banner" role="status">
              Mac offline. Read only, from {clockTime(connection.since)}
            </div>
          )}
          <CurrentScreen place={place} />
          {place.screen === "home" && <AddButton />}
        </div>
        {sheet?.kind === "add" && <AddMenu />}
        {sheet && <SheetHost key={sheet.kind} board={board} sheet={sheet} moduleInView={moduleInView} />}
      </div>
    </PhoneShellProvider>
  );
}

/** Keyed by place, so each opens fresh; home keeps its tabs in place while modules change. */
function CurrentScreen({ place }: { place: Place }) {
  switch (place.screen) {
    case "home":
      return <HomeScreen moduleId={place.moduleId} />;
    case "search":
      return <SearchScreen />;
    case "ticket":
      return <TicketScreen key={placeKey(place)} ticketId={place.ticketId} />;
    case "agent":
    case "conversation":
      return <AgentScreen key={placeKey(place)} place={place} />;
  }
}

