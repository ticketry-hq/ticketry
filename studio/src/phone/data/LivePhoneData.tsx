import { lazy, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import type { PairedMac, PhoneLink } from "../link/phoneLink";
import { createPhoneActions } from "./actions/phoneActions";
import { conversationOptions } from "./board/conversationOptions";
import { moveOptions } from "./board/moveOptions";
import { startOptions } from "./board/startOptions";
import { usePhoneBoard } from "./board/usePhoneBoard";
import { boardView } from "./boardView";
import { useConversation } from "./conversation/useConversation";
import {
  PhoneDataProvider,
  type ConversationOptions,
  type PhoneData,
  type StartOptions,
} from "./phoneData";
import { createPhoneSession, usePhoneSession } from "./phoneSession";
import { useTicketDetail } from "./useTicketDetail";
import { useTicketRuns } from "./useTicketRuns";

const NO_BOARD: ConversationOptions = { blocked: "The board is still loading.", agents: [] };
const NOTHING_LOADED: StartOptions = {
  ...NO_BOARD,
  waitingFor: [],
  suggestedAgent: "claude",
  savedModel: null,
  buildNow: null,
  group: null,
};

/** Supplies the screens from one paired Mac, live while mounted. */
export function LivePhoneData(props: {
  link: PhoneLink;
  mac: PairedMac;
  /** The Mac removed this phone, which has now forgotten it too; pairing is next. */
  onRemoved: () => void;
  children: ReactNode;
}) {
  // Another Mac is another session, with nothing carried over.
  return <LiveMac key={props.mac.macId} {...props} />;
}

function LiveMac({ link, mac, onRemoved, children }: Parameters<typeof LivePhoneData>[0]) {
  // Built during the first render, so a saved board is on the first screen.
  const [session] = useState(() => createPhoneSession(link, mac));
  useEffect(() => session.start(), [session]);

  const { connection, projectId, loadFailure } = usePhoneSession();
  const { state } = connection;
  const data = usePhoneBoard(projectId);
  useEffect(() => {
    if (data && state === "live") session.boardChanged();
  }, [session, data, state]);

  const removed = useRef(onRemoved);
  removed.current = onRemoved;
  useEffect(() => {
    if (state !== "removed") return;
    // The sign-in is useless either way, so a phone that cannot delete it
    // still goes on to pairing.
    void session.forget().catch(() => {}).then(() => removed.current());
  }, [session, state]);

  // The actions outlive a render, and act on the board as it is when they run.
  const latest = useRef(data);
  latest.current = data;
  const actions = useMemo(() => createPhoneActions({
    link,
    connection: () => usePhoneSession.getState().connection,
    projectId: () => usePhoneSession.getState().projectId,
    moveOptions: (ticketId) =>
      latest.current ? moveOptions(latest.current.board, latest.current.catalog, ticketId) : [],
    reloadTickets: () => session.reloadTickets(),
    reloadConversations: () => session.reloadConversations(),
    onSpoke: session.runChanges.emit,
  }), [link, session]);

  const [PadData] = useState(() => lazy(async () => {
    const { livePadData } = await import("../pad/data/livePadData");
    return { default: livePadData({ link, session }) };
  }));

  const value = useMemo((): PhoneData => ({
    macId: mac.macId,
    macName: mac.macName,
    board: boardView(data?.board ?? null, connection, loadFailure),
    connection,
    actions,
    retry: session.retry,
    disconnect: session.forget,
    moveOptions: (ticketId) => data ? moveOptions(data.board, data.catalog, ticketId) : [],
    startOptions: (ticketId) =>
      data ? startOptions(data.board, data.catalog, ticketId) : NOTHING_LOADED,
    conversationOptions: (moduleId) =>
      data ? conversationOptions(data.catalog, moduleId) : NO_BOARD,
    useTicketDetail: (ticketId) =>
      useTicketDetail(session.ticketChanges, ticketId, state),
    useTicketRuns,
    useConversation: (runId) =>
      useConversation(link, session.runChanges, runId, state),
    PadData,
  }), [PadData, mac.macId, mac.macName, data, connection, loadFailure, actions, session, link]);

  return <PhoneDataProvider value={value}>{children}</PhoneDataProvider>;
}
