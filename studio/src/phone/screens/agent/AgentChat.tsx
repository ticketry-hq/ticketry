import { useCallback, useRef } from "react";

import { usePhoneData, type Loaded, type PhoneRun } from "../../data/phoneData";
import type { RunConversation } from "../../link/runConversation";
import { agentName } from "../../parts/agentName";
import { nextWaiting } from "../../parts/boardSelectors";
import { DownIcon } from "../../parts/icons";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { subjectKey, subjectName, subjectPlace, type RunSubject } from "../../parts/runSubject";
import { useFocusOnOpen } from "../../parts/Screen";
import { EntryView, OutgoingView, StartingPrompt } from "./ConversationEntries";
import { PermissionButtons, PermissionCard } from "./PermissionRequest";
import { QuestionCard } from "./QuestionCard";
import { ReplyBox } from "./ReplyBox";
import { StartAgain } from "./StartAgain";
import { usePersonAnswer } from "./usePersonAnswer";
import { useQuestionSteps } from "./useQuestionSteps";
import { useReplies } from "./useReplies";
import { useStickToBottom } from "./useStickToBottom";

export const ENDED_HERE = "Stopped by you. Files it changed are still on your Mac.";
export const ENDED_THERE = "This agent has ended. Files it changed are still on your Mac.";

type RunStatus = "live" | "stopped" | "ended";

export function AgentChat({
  subject,
  run,
  status,
  draftKey = subjectKey(subject),
}: {
  subject: RunSubject;
  run: PhoneRun;
  status: RunStatus;
  draftKey?: string;
}) {
  const { board, locked, open, say, showSheet } = usePhoneShell();
  const loaded = usePhoneData().useConversation(isPendingRun(run) ? null : run.id);
  const conversation = loaded.status === "ready" ? loaded.value : null;
  const live = status === "live" && run.label !== "failed";
  const request = live ? (conversation?.request ?? null) : null;

  const next = nextWaiting(board, subject);
  const latestNext = useRef(next);
  latestNext.current = next;
  /** Answering is often a round: offer the next agent that waits. */
  const saySent = useCallback(() => {
    const waiting = latestNext.current;
    say(
      "Sent",
      waiting
        ? {
            label: `Next: ${subjectName(waiting)}`,
            run: () => open(subjectPlace(waiting), { replace: true }),
          }
        : undefined,
    );
  }, [say, open]);

  const replies = useReplies(run.id, draftKey, conversation, saySent);
  const { attempt, send } = usePersonAnswer(run.id, request, saySent);
  const steps = useQuestionSteps(request?.kind === "question" ? request : null, attempt, send);
  // Once an answer is on its way, what is typed next is a message, not an answer.
  const answered = attempt?.status === "sending" || attempt?.status === "sent";
  const answering = !!request?.answerable && !!steps && !answered;

  const scroller = useRef<HTMLElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const { onScroll, hasNew, jumpToEnd } = useStickToBottom(
    scroller,
    content,
    `agent:${run.id}`,
    newestOutput(conversation),
  );
  useFocusOnOpen(scroller);

  const sendText = (text: string) => {
    jumpToEnd();
    if (answering) steps.type(text);
    else replies.send(text);
  };

  return (
    <>
      <main className="screen out" ref={scroller} tabIndex={-1} onScroll={onScroll}>
        <div className="chat" ref={content}>
          {conversation?.truncated && <p className="entry notice">Earlier messages are on your Mac.</p>}
          {conversation?.entries.map((entry, at) =>
            // Ticketry wrote a ticket's first message; a conversation's is the person's own.
            subject.kind === "ticket" && at === 0 && entry.kind === "person"
              && !conversation.truncated ? (
              <StartingPrompt key={entry.id} text={entry.text} />
            ) : (
              <EntryView key={entry.id} entry={entry} />
            ),
          )}
          {request?.kind === "permission" && <PermissionCard agent={run.agent} request={request} />}
          {request?.kind === "question" && (
            <QuestionCard
              key={request.id}
              request={request}
              steps={steps}
              attempt={attempt}
              locked={locked}
              send={send}
            />
          )}
          {replies.outgoing.map((reply) => (
            <OutgoingView
              key={reply.requestId}
              reply={reply}
              locked={locked}
              onRetry={replies.retry}
              onEdit={replies.edit}
            />
          ))}
          <ChatTail run={run} status={status} loaded={loaded} conversation={conversation} />
        </div>
      </main>
      <div className="new-output-place">
        {hasNew && (
          <button type="button" className="new-output" onClick={jumpToEnd}>
            New output <DownIcon />
          </button>
        )}
      </div>
      {!live ? (
        <StartAgain subject={subject} />
      ) : request && !request.answerable ? null : request?.kind === "permission" ? (
        <footer className="dock">
          <PermissionButtons request={request} attempt={attempt} locked={locked} send={send} />
        </footer>
      ) : (
        <footer className="dock">
          <ReplyBox
            draftKey={draftKey}
            label={answering ? "Type an answer" : `Message ${agentName(run.agent)}`}
            placeholder={answering ? "Or type an answer" : `Message ${agentName(run.agent)}`}
            note={answering ? "This will answer the question." : undefined}
            canStop={!answering && (conversation?.working || isBusy(run))}
            ready={!isPendingRun(run)}
            onSend={sendText}
            onStop={() => showSheet({ kind: "stop", run })}
          />
        </footer>
      )}
    </>
  );
}

/** Changes when there is something new to read, not whenever the chat's state does. */
function newestOutput(conversation: RunConversation | null): string {
  const last = conversation?.entries.at(-1);
  return [last?.id, last?.text.length, last?.status, conversation?.request?.id].join();
}

const isBusy = (run: PhoneRun) => run.label === "working" || run.label === "starting";

/** The last line of the chat: what is going on now, or why there is nothing to read. */
function ChatTail({
  run,
  status,
  loaded,
  conversation,
}: {
  run: PhoneRun;
  status: RunStatus;
  loaded: Loaded<RunConversation>;
  conversation: RunConversation | null;
}) {
  const { retry } = usePhoneData();
  const { locked } = usePhoneShell();
  const empty = !conversation?.entries.length;
  if (status === "stopped") return <p className="entry tail">{ENDED_HERE}</p>;
  if (status === "ended") return <p className="entry tail">{ENDED_THERE}</p>;
  if (isPendingRun(run) || (run.label === "starting" && empty)) {
    return <p className="entry tail">Opening a session on your Mac…</p>;
  }
  if (!conversation && locked) {
    return (
      <p className="centered">
        Agent output stays on your Mac. It will show here when the Mac is back.
      </p>
    );
  }
  if (loaded.status === "failed" && !locked) {
    return (
      <p className="entry tail" role="alert">
        The chat did not load. {loaded.message}{" "}
        <button type="button" className="inline" onClick={retry}>
          Try again
        </button>
      </p>
    );
  }
  if (!conversation) return <p className="entry tail">Loading the chat…</p>;
  if (run.label === "failed" && !conversation.entries.some((entry) => entry.kind === "error")) {
    return <p className="entry error">The agent stopped with a problem. Open it on your Mac to see more.</p>;
  }
  const last = conversation.entries.at(-1);
  if (conversation.working && !conversation.request && last?.status !== "running") {
    return <p className="entry tail">Working…</p>;
  }
  return null;
}
