import type { ReactNode } from "react";

import type { PhoneRun } from "../../data/phoneData";
import { ENDED_WORDS } from "../../parts/boardSelectors";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { isOverByFailure, type RunSubject } from "../../parts/runSubject";
import { useStoppedHere } from "../../parts/stoppedRuns";
import { AgentChat } from "./AgentChat";
import { ENDED_HERE, ENDED_THERE } from "./ChatTail";
import { StartAgain } from "./StartAgain";
import { UnsentWordsOfTicket } from "./UnsentWords";

export interface AgentStanding {
  readonly status: "live" | "stopped" | "ended";
  /** How it is over, in a word, or null while it is live. */
  readonly over: string | null;
  /** There is something left to do with it. */
  readonly hasMore: boolean;
}

/** How a run stands for the person: a stop made here counts before the board has heard of it. */
export function useAgentStanding(subject: RunSubject, run: PhoneRun | null, live: boolean): AgentStanding {
  const { board } = usePhoneShell();
  const [stoppedHere] = useStoppedHere(run?.id ?? null);
  const status = stoppedHere ? "stopped" : live ? "live" : "ended";
  const onThisMac = !!run && !run.otherMac;
  const failed = status === "live" && isOverByFailure(subject, run);
  const conversation = subject.kind === "conversation" ? subject.conversation : null;
  const over = stoppedHere ? "Stopped" : ENDED_WORDS[conversation?.ended ?? "ended"];
  // An ended chat can be closed while it is listed; an ended ticket run has nothing left to do.
  const hasMore = conversation
    ? onThisMac && board.conversationById.has(conversation.id)
    : status === "live" && onThisMac && (!failed || run.chat) && !isPendingRun(run);
  return { status, over: status === "live" ? null : over, hasMore };
}

/**
 * One agent without its header. Which parts it has depends on where the run
 * lives: a chat on this Mac is read and answered here, a terminal can only be
 * stopped, and a run on another Mac can only be looked at.
 */
export function AgentBody({
  subject,
  run,
  status,
}: {
  subject: RunSubject;
  run: PhoneRun | null;
  status: AgentStanding["status"];
}) {
  if (run && !run.otherMac && run.chat) {
    return <AgentChat subject={subject} run={run} status={status} />;
  }
  const failed = status === "live" && isOverByFailure(subject, run);
  return (
    <>
      <AgentMessage text={statusOnly(run, status)}>
        {!run && subject.kind === "ticket" && <UnsentWordsOfTicket ticket={subject.ticket} />}
      </AgentMessage>
      {!run?.otherMac && (
        <StatusDock subject={subject} run={run} over={status !== "live" || failed} />
      )}
    </>
  );
}

function statusOnly(run: PhoneRun | null, status: AgentStanding["status"]): string {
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

export function AgentMessage({ text, children }: { text: string; children?: ReactNode }) {
  return (
    <main className="screen out" tabIndex={-1}>
      <p className="centered">{text}</p>
      {children}
    </main>
  );
}
