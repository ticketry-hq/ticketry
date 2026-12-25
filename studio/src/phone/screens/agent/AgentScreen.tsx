import { useEffect } from "react";

import { usePhoneData, type PhoneRun } from "../../data/phoneData";
import type { AgentPlace } from "../../navigation/navigationStack";
import { useRemembered } from "../../navigation/screenMemory";
import { ENDED_WORDS } from "../../parts/boardSelectors";
import { BackIcon } from "../../parts/icons";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { conversationSubject, ticketSubject, type RunSubject } from "../../parts/runSubject";
import { useStoppedHere } from "../../parts/stoppedRuns";
import { ToastPlace } from "../../parts/toast";
import { AgentChat, ENDED_HERE, ENDED_THERE } from "./AgentChat";
import { AgentHeader } from "./AgentHeader";
import { StartAgain } from "./StartAgain";

/**
 * One agent, on a ticket or in a conversation. Which parts it has depends on
 * where the run lives: a chat on this Mac is read and answered here, a terminal
 * can only be stopped, and a run on another Mac can only be looked at.
 */
export function AgentScreen({ place }: { place: AgentPlace }) {
  return place.screen === "agent"
    ? <TicketAgent ticketId={place.ticketId} />
    : <ConversationAgent runId={place.runId} />;
}

function TicketAgent({ ticketId }: { ticketId: string }) {
  const { board } = usePhoneShell();
  const live = board.runByTicket.get(ticketId) ?? null;
  const last = useLastSeen(`run:${ticketId}`, live && !isPendingRun(live) ? live : null);
  const ticket = board.ticketById.get(ticketId);
  return ticket
    ? <Agent subject={ticketSubject(ticket)} run={live ?? last} live={!!live} />
    : <Gone text="This ticket is no longer on the board." />;
}

function ConversationAgent({ runId }: { runId: string }) {
  const { board } = usePhoneShell();
  const listed = board.conversationById.get(runId) ?? null;
  const last = useLastSeen(`conversation:${runId}`, listed);
  const conversation = listed ?? last;
  useSeenHere(runId, !!listed?.outsideActivity && !listed.run.otherMac);
  return conversation ? (
    <Agent
      subject={conversationSubject(conversation)}
      run={conversation.run}
      live={!!listed && !listed.ended}
    />
  ) : (
    <Gone text="This conversation is no longer on the list." />
  );
}

/** What ends or is closed leaves the board; the one just read should not vanish from under the reader. */
function useLastSeen<T>(key: string, now: T | null): T | null {
  const [last, setLast] = useRemembered<T | null>(`last-${key}`, null);
  useEffect(() => {
    if (now && now !== last) setLast(now);
  }, [now, last, setLast]);
  return last;
}

/** Opening a chat clears its mark. One the Mac refuses to clear stays, and is tried at the next opening. */
function useSeenHere(runId: string, marked: boolean): void {
  const { actions, connection } = usePhoneData();
  const live = connection.state === "live";
  useEffect(() => {
    if (marked && live) void actions.acknowledgeActivity({ runId });
  }, [actions, live, marked, runId]);
}

function Agent({ subject, run, live }: { subject: RunSubject; run: PhoneRun | null; live: boolean }) {
  const [stoppedHere] = useStoppedHere(run?.id ?? null);
  const status = stoppedHere ? "stopped" : live ? "live" : "ended";
  const onThisMac = !!run && !run.otherMac;
  const failed = status === "live" && run?.label === "failed";
  const conversation = subject.kind === "conversation" ? subject.conversation : null;
  const over = stoppedHere ? "Stopped" : ENDED_WORDS[conversation?.ended ?? "ended"];
  // An ended chat can still be closed; an ended ticket run has nothing left to do.
  const hasMore = conversation
    ? onThisMac && (live || conversation.ended !== null)
    : status === "live" && onThisMac && (!failed || run.chat) && !isPendingRun(run);
  return (
    <>
      <AgentHeader subject={subject} run={run} over={status === "live" ? null : over} hasMore={hasMore} />
      <ToastPlace at="top" />
      {onThisMac && run.chat ? (
        <AgentChat subject={subject} run={run} status={status} />
      ) : (
        <>
          <Message text={statusOnly(run, status)} />
          {!run?.otherMac && (
            <StatusDock subject={subject} run={run} over={status !== "live" || failed} />
          )}
        </>
      )}
    </>
  );
}

function statusOnly(run: PhoneRun | null, status: "live" | "stopped" | "ended"): string {
  if (!run) return "No agent is running on this ticket.";
  if (status === "stopped") return ENDED_HERE;
  if (status === "ended") return ENDED_THERE;
  if (run.otherMac) return `Runs on ${run.otherMac}. Open it there.`;
  return "This agent runs in a terminal. Open it in Ticketry on your Mac to read or reply.";
}

function StatusDock({
  subject,
  run,
  over,
}: {
  subject: RunSubject;
  run: PhoneRun | null;
  over: boolean;
}) {
  const { locked, showSheet } = usePhoneShell();
  if (over || !run) return <StartAgain subject={subject} first={!run} />;
  return (
    <footer className="dock">
      <button
        type="button"
        className="btn sec danger"
        disabled={locked}
        onClick={() => showSheet({ kind: "stop", run })}
      >
        Stop agent…
      </button>
    </footer>
  );
}

function Gone({ text }: { text: string }) {
  const { back } = usePhoneShell();
  return (
    <>
      <header className="head">
        <button type="button" className="icon" aria-label="Back" onClick={back}>
          <BackIcon />
        </button>
      </header>
      <Message text={text} />
    </>
  );
}

function Message({ text }: { text: string }) {
  return (
    <main className="screen out" tabIndex={-1}>
      <p className="centered">{text}</p>
    </main>
  );
}
