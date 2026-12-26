import { lazy, useMemo, useState, useSyncExternalStore } from "react";

import type {
  ConversationOptions,
  Loaded,
  MoveOption,
  PhoneData,
  PhoneModule,
  PhoneRun,
  StartOptions,
  TicketDetail,
} from "../data/phoneData";
import type { RunConversation } from "../link/runConversation";
import type { DemoMac, DemoState } from "./demoMac";
import { DEMO_STATES, demoId, type DemoTicket } from "./demoTickets";

const isMet = (ticket: DemoTicket | undefined) =>
  !ticket || ["review", "done", "cancelled"].includes(ticket.stateId);

const noFolder = (module: PhoneModule | undefined) =>
  module?.folderLinked
    ? null
    : `${module?.name ?? "This module"} has no folder on your Mac, so an agent has nowhere to work. Link one in Ticketry on the Mac.`;

/** Also one whose tab is hidden on the Mac. */
const findModule = ({ modules, hiddenModules }: DemoState, moduleId: string | null) =>
  [...modules, ...hiddenModules].find(({ id }) => id === moduleId);

const conversationOptions = (state: DemoState, moduleId: string): ConversationOptions => ({
  blocked: noFolder(findModule(state, moduleId)),
  agents: state.agents,
});

function startOptions(state: DemoState, ticketId: string): StartOptions {
  const find = (id: string) => state.tickets.find((ticket) => ticket.id === id);
  const ticket = find(ticketId)!;
  const module = findModule(state, ticket.moduleId);
  const children = state.tickets.filter((other) => other.parentId === ticketId);
  const open = children.filter((child) => !isMet(child));
  return {
    blocked: noFolder(module),
    waitingFor: ticket.blockedBy.map(find).filter((other): other is DemoTicket => !isMet(other)),
    agents: state.agents,
    suggestedAgent: "claude",
    savedModel: ticketId === demoId(915) ? "Opus 5.6" : null,
    buildNow: ticket.stateId === "ideas" && !children.length ? { targetState: "Implement" } : null,
    group: open.length ? { count: open.length } : null,
  };
}

function moveOptions(mac: DemoMac, ticketId: string): MoveOption[] {
  const from = mac.read().tickets.find((ticket) => ticket.id === ticketId)?.stateId;
  const fromName = DEMO_STATES.find((state) => state.id === from)?.name;
  return DEMO_STATES.map((state) => {
    // One step the invented workflow does not have, so the reason has a place to show.
    const blocked =
      from === "ideas" && state.id === "review"
        ? `Its workflow has no step from ${fromName} to ${state.name}.`
        : null;
    return {
      state,
      current: state.id === from,
      blocked,
      arrival: state.id === from || blocked ? null : mac.arrival(ticketId, state.id),
    };
  });
}

const CLOSED = "It is not on this Mac any more.";

/** The screens' contract, answered by a {@link DemoMac}. */
export function useDemoPhoneData(mac: DemoMac): PhoneData {
  const state = useSyncExternalStore(mac.subscribe, mac.read);
  const { modules, hiddenModules, tickets, runs, conversations, boardProblem, connection } = state;
  const board = useMemo(
    () => mac.board(),
    // The board is made of exactly these; a chat growing must not rebuild it.
    [mac, modules, hiddenModules, tickets, runs, conversations, boardProblem],
  );
  const [PadData] = useState(() => lazy(async () => {
    const { demoPadData } = await import("../pad/demo/demoPadData");
    return { default: demoPadData(mac) };
  }));
  return useMemo<PhoneData>(
    () => ({
      macId: "demo",
      macName: mac.name,
      board,
      connection,
      actions: mac.actions,
      retry: () => {
        // A board that is there stays while the Mac is asked again.
        if (mac.read().boardProblem) mac.change({ boardProblem: "loading" });
        setTimeout(() => mac.change({
          boardProblem: null, unreadChats: {}, connection: { state: "live" },
        }), mac.pace.answer * 2);
      },
      disconnect: async () => mac.change({ boardProblem: null }),
      moveOptions: (ticketId) => moveOptions(mac, ticketId),
      startOptions: (ticketId) => startOptions(mac.read(), ticketId),
      conversationOptions: (moduleId) => conversationOptions(mac.read(), moduleId),
      useTicketDetail: (ticketId) => useDemoDetail(mac, ticketId),
      useTicketRuns: (ticketId) => useDemoRuns(mac, ticketId),
      useConversation: (runId) => useDemoChat(mac, runId),
      PadData,
    }),
    [mac, board, connection, PadData],
  );
}

function useDemoRuns(mac: DemoMac, tickets: string | readonly string[]): readonly PhoneRun[] {
  const { runs, moreRuns } = useSyncExternalStore(mac.subscribe, mac.read);
  return useMemo(
    () => typeof tickets === "string" ? mac.runsOf(tickets) : tickets.flatMap((id) => mac.runsOf(id)),
    // It is made of exactly these.
    [mac, tickets, runs, moreRuns],
  );
}

function useDemoDetail(mac: DemoMac, ticketId: string): Loaded<TicketDetail> {
  const { tickets } = useSyncExternalStore(mac.subscribe, mac.read);
  const ticket = tickets.find((other) => other.id === ticketId);
  return useMemo(
    () =>
      ticket
        ? { status: "ready", value: { ticketId, description: ticket.description } }
        : { status: "failed", message: CLOSED },
    [ticket, ticketId],
  );
}

function useDemoChat(mac: DemoMac, runId: string | null): Loaded<RunConversation> {
  const { chats, unreadChats, connection } = useSyncExternalStore(mac.subscribe, mac.read);
  const chat = runId ? chats[runId] : undefined;
  const unread = runId ? unreadChats[runId] : undefined;
  return useMemo(() => {
    if (!runId) return { status: "loading" };
    // As on a real phone: a chat once read stays readable, a new one needs the Mac.
    if (!mac.readChats.has(runId)) {
      if (connection.state !== "live") return { status: "failed", message: "Your Mac is offline." };
      if (unread) return unread;
      mac.readChats.add(runId);
    }
    return chat ? { status: "ready", value: chat } : { status: "failed", message: CLOSED };
  }, [mac, runId, chat, unread, connection.state]);
}
