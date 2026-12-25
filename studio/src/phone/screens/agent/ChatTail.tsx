import { usePhoneData, type Loaded, type PhoneRun } from "../../data/phoneData";
import type { RunConversation } from "../../link/runConversation";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { isOverByFailure, type RunSubject } from "../../parts/runSubject";

export const ENDED_HERE = "Stopped by you. Files it changed are still on your Mac.";
export const ENDED_THERE = "This agent has ended. Files it changed are still on your Mac.";

/** The end of the chat: what is going on now, how it ended, or why there is nothing to read. */
export function ChatTail({
  subject,
  run,
  status,
  loaded,
}: {
  subject: RunSubject;
  run: PhoneRun;
  status: "live" | "stopped" | "ended";
  loaded: Loaded<RunConversation>;
}) {
  const conversation = loaded.status === "ready" ? loaded.value : null;
  if (status !== "live") {
    return (
      <>
        {/* Without this, a chat that is not here yet would look like an empty one. */}
        {!conversation && !isPendingRun(run) && <NotReadYet loaded={loaded} />}
        <p className="entry tail">{status === "stopped" ? ENDED_HERE : ENDED_THERE}</p>
      </>
    );
  }
  if (isPendingRun(run) || (run.label === "starting" && !conversation?.entries.length)) {
    return <p className="entry tail">Opening a session on your Mac…</p>;
  }
  if (!conversation) return <NotReadYet loaded={loaded} />;
  if (isOverByFailure(subject, run) && !conversation.entries.some((entry) => entry.kind === "error")) {
    return <p className="entry error">The agent stopped with a problem. Open it on your Mac to see more.</p>;
  }
  if (subject.kind === "conversation" && run.label === "failed" && failedWithoutAWord(conversation)) {
    return <p className="entry error">The agent ran into a problem. Open this chat on your Mac to see more.</p>;
  }
  const last = conversation.entries.at(-1);
  if (conversation.working && !conversation.request && last?.status !== "running") {
    return <p className="entry tail">Working…</p>;
  }
  return null;
}

/** Stands in for a chat that was never read here: it is on its way, or why it is not. */
function NotReadYet({ loaded }: { loaded: Loaded<RunConversation> }) {
  const { retry } = usePhoneData();
  const { locked } = usePhoneShell();
  if (locked) {
    return (
      <p className="centered">
        Agent output stays on your Mac. It will show here when the Mac is back.
      </p>
    );
  }
  if (loaded.status === "failed") {
    return (
      <p className="entry tail" role="alert">
        The chat did not load. {loaded.message}{" "}
        <button type="button" className="inline" onClick={retry}>
          Try again
        </button>
      </p>
    );
  }
  return <p className="entry tail">Loading the chat…</p>;
}

/** The last step left no problem to read. One above what the person said since is an older step's. */
function failedWithoutAWord({ entries, working }: RunConversation): boolean {
  const last = [...entries].reverse().find(({ kind, status }) =>
    // A message that still waits its turn has started no step.
    kind === "error" || (kind === "person" && status !== "running"));
  return !working && last?.kind !== "error";
}
