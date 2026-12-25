import { useCallback, useRef } from "react";

import { usePhoneData, type PhoneRun } from "../../data/phoneData";
import type { RunConversation } from "../../link/runConversation";
import { agentName } from "../../parts/agentName";
import { nextWaiting } from "../../parts/boardSelectors";
import { DownIcon } from "../../parts/icons";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { isOverByFailure, subjectName, subjectPlace, type RunSubject } from "../../parts/runSubject";
import { replyKey } from "../../parts/replyDrafts";
import { useFocusOnOpen } from "../../parts/Screen";
import { ChatTail } from "./ChatTail";
import { EntryView, OutgoingView, StartingPrompt } from "./ConversationEntries";
import { PermissionButtons, PermissionCard } from "./PermissionRequest";
import { QuestionCard } from "./QuestionCard";
import { ReplyBox } from "./ReplyBox";
import { StartAgain } from "./StartAgain";
import { UnsentWords } from "./UnsentWords";
import { usePersonAnswer } from "./usePersonAnswer";
import { useQuestionSteps } from "./useQuestionSteps";
import { useReplies } from "./useReplies";
import { useStickToBottom } from "./useStickToBottom";

export function AgentChat({
  subject,
  run,
  status,
}: {
  subject: RunSubject;
  run: PhoneRun;
  status: "live" | "stopped" | "ended";
}) {
  const { board, locked, open, say, showSheet } = usePhoneShell();
  const loaded = usePhoneData().useConversation(isPendingRun(run) ? null : run.id);
  const conversation = loaded.status === "ready" ? loaded.value : null;
  const live = status === "live" && !isOverByFailure(subject, run);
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

  const replies = useReplies(run, conversation, saySent);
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
          {replies.outgoing.map((reply) => (live || reply.status !== "failed") && (
            <OutgoingView
              key={reply.requestId}
              reply={reply}
              locked={locked}
              onRetry={replies.retry}
              onEdit={replies.edit}
            />
          ))}
          {!live && <UnsentWords subject={subject} run={run} />}
          <ChatTail subject={subject} run={run} status={status} loaded={loaded} />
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
            draftKey={replyKey(run)}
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
