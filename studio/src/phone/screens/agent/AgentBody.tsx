import type { PhoneRun } from "../../data/phoneData";
import { ENDED_WORDS } from "../../parts/boardSelectors";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { RunSubject } from "../../parts/runSubject";
import { useStoppedHere } from "../../parts/stoppedRuns";
import { AgentChat, ENDED_HERE, ENDED_THERE } from "./AgentChat";
import { StartAgain } from "./StartAgain";

export interface AgentStanding {
  readonly status: "live" | "stopped" | "ended";
  /** How it is over, in a word, or null while it is live. */
  readonly over: string | null;
  /** There is something left to do with it. */
  readonly hasMore: boolean;
}

/** How a run stands for the person: a stop made here counts before the board has heard of it. */
export function useAgentStanding(subject: RunSubject, run: PhoneRun | null, live: boolean): AgentStanding {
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
  draftKey,
}: {
  subject: RunSubject;
  run: PhoneRun | null;
  status: AgentStanding["status"];
  /** What an unsent reply is kept under, where its subject has more than one chat. */
  draftKey?: string;
}) {
  if (run && !run.otherMac && run.chat) {
    return <AgentChat subject={subject} run={run} status={status} draftKey={draftKey} />;
  }
  const failed = status === "live" && run?.label === "failed";
  return (
    <>
      <AgentMessage text={statusOnly(run, status)} />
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

export function AgentMessage({ text }: { text: string }) {
  return (
    <main className="screen out" tabIndex={-1}>
      <p className="centered">{text}</p>
    </main>
  );
}
