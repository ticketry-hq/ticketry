import { useLayoutEffect, useRef, useSyncExternalStore } from "react";

import type { PhoneRun, PhoneTicket } from "../../data/phoneData";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { ticketSubject } from "../../parts/runSubject";
import { AgentBody, AgentMessage, useAgentStanding } from "../../screens/agent/AgentBody";
import { useLastSeen, useTicketAgent } from "../../screens/agent/agentOnScreen";
import { usePadData } from "../data/padData";
import { usePadShell } from "../shell/padShellContext";
import { runAt, useTicketChats, type TicketChats } from "./ticketChats";

/** One chat of the ticket. Only the one on screen is read: reading stops when its tab is left. */
export function TicketChat({ ticket, runId }: { ticket: PhoneTicket; runId: string | null }) {
  const chats = useTicketChats(ticket);
  useOwnTab(runId, chats);
  return runId
    ? <NamedChat ticket={ticket} runId={runId} chats={chats} />
    : <CurrentChat ticket={ticket} chats={chats} />;
}

/** The ticket's only agent, or the one that takes its place. */
function CurrentChat({ ticket, chats }: { ticket: PhoneTicket; chats: TicketChats }) {
  const { run, live } = useTicketAgent(ticket.id);
  return <Chat ticket={ticket} run={run} live={live} chats={chats} />;
}

/** One of several, or one that ended earlier. */
function NamedChat({ ticket, runId, chats }: { ticket: PhoneTicket; runId: string; chats: TicketChats }) {
  const live = runAt(chats, runId);
  const last = useLastSeen(`chat:${runId}`, live);
  const earlier = usePadData().ticket.useEarlierRuns(ticket.id);
  const ended = earlier.status === "ready"
    ? earlier.value.find(({ run }) => run.id === runId)?.run
    : undefined;
  const run = live ?? last ?? ended ?? null;
  if (run) return <Chat ticket={ticket} run={run} live={!!live} chats={chats} />;
  if (earlier.status === "loading") return <AgentMessage text="Loading the chat…" />;
  return (
    <AgentMessage
      text={earlier.status === "failed"
        ? `The chat did not load. ${earlier.message}`
        : "This chat is no longer on your Mac."}
    />
  );
}

function Chat({
  ticket,
  run,
  live,
  chats,
}: {
  ticket: PhoneTicket;
  run: PhoneRun | null;
  live: boolean;
  chats: TicketChats;
}) {
  const subject = ticketSubject(ticket);
  const { status } = useAgentStanding(subject, run, live);
  const draftKey = useDraftKey(ticket.id, run, chats);
  return <AgentBody subject={subject} run={run} status={status} draftKey={draftKey} />;
}

/**
 * What a reply being written is kept under. The ticket itself, as on the
 * phone, for its first agent; with others beside it, each has its own.
 */
function useDraftKey(ticketId: string, run: PhoneRun | null, { tabs }: TicketChats): string {
  const { unsent } = usePhoneShell();
  const hasOwnDraft = useSyncExternalStore(
    unsent.subscribe,
    () => !!run && !!unsent.read().replies[run.id],
  );
  const isLater = !!run && tabs.length > 1 && tabs[0]!.run.id !== run.id;
  return run && (hasOwnDraft || isLater) ? run.id : ticketId;
}

/**
 * With several chats, the open one gets a place that names it: the board may
 * show another one next, and what is being read must not change by itself. A
 * chat just started here is the one to stay with.
 */
function useOwnTab(runId: string | null, { tabs, shown }: TicketChats): void {
  const { showTab } = usePadShell();
  const open = useRef<{ id: string; pending: boolean } | null>(null);
  useLayoutEffect(() => {
    if (runId || !shown) return;
    const before = open.current;
    open.current = { id: shown.id, pending: isPendingRun(shown) };
    if (open.current.pending || tabs.length < 2) return;
    const wanted = before?.pending ? shown.newestId : before?.id;
    const next = tabs.find(({ run }) => run.id === wanted) ?? tabs.find(({ run }) => run.id === shown.id);
    if (next) showTab(next.place);
  }, [runId, shown, tabs, showTab]);
}
