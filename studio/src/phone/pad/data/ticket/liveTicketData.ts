import { useMemo } from "react";

import { usePhoneData, type PhoneState } from "../../../data/phoneData";
import type { LivePadOptions } from "../livePadData";
import { useTicketEarlierRuns } from "./earlierRuns";
import { useReviewFindings } from "./reviewFindings";
import { startChoices } from "./startChoices";
import type { TicketData } from "./ticketData";
import { useTicketHistory } from "./ticketHistory";
import { createTicketWrites } from "./ticketWrites";
import { usePhoneCatalog } from "./usePhoneCatalog";

const NO_STATES: ReadonlyMap<string, PhoneState> = new Map();

function useBoard() {
  const { board } = usePhoneData();
  return board.status === "ready" ? board.board : null;
}

export function liveTicketData({ session }: LivePadOptions): TicketData {
  const { ticketChanges } = session;
  return {
    useTicketTypes() {
      const catalog = usePhoneCatalog();
      return useMemo(
        () => (catalog?.types ?? [])
          .filter(({ level }) => level === "task")
          .map(({ id, name }) => ({ id, name })),
        [catalog],
      );
    },
    useStartChoices(ticketId) {
      const board = useBoard();
      const catalog = usePhoneCatalog();
      return useMemo(() => startChoices(board, catalog, ticketId), [board, catalog, ticketId]);
    },
    useHistory: (ticketId, limit) =>
      useTicketHistory(ticketChanges, ticketId, limit, useBoard()?.stateById ?? NO_STATES),
    useFindings: (ticketId) =>
      useReviewFindings(ticketChanges, ticketId, useBoard(), usePhoneCatalog()),
    useEarlierRuns: (ticketId) => useTicketEarlierRuns(ticketChanges, ticketId),
    ...createTicketWrites({ reloadTickets: () => session.reloadTickets() }),
  };
}
