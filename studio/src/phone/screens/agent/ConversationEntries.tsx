import { memo, useState } from "react";

import type { ConversationEntry } from "../../link/runConversation";
import { Markdown } from "../../parts/markdown";
import type { OutgoingReply } from "../../parts/unsentText";

/** A pasted log or a long brief should not push the agent's words off the screen. */
const LONG_LINES = 8;
const LONG_CHARACTERS = 480;

function PersonText({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const long = text.length > LONG_CHARACTERS || text.split("\n").length > LONG_LINES;
  return (
    <>
      <div className={long && !open ? "words short" : "words"}>{text}</div>
      {long && (
        <button type="button" className="inline" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? "Show less" : "Show all"}
        </button>
      )}
    </>
  );
}

/** What started the run. Ticketry writes most of it, so it opens only when asked. */
export function StartingPrompt({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="entry person">
      <button type="button" className="inline" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? "Hide starting prompt" : "Show starting prompt"}
      </button>
      {open && <div className="words">{text}</div>}
    </div>
  );
}

/** Each poll brings new objects for the same words; only changed entries redraw. */
export const EntryView = memo(
  function EntryView({ entry }: { entry: ConversationEntry }) {
    const { kind, status, text, detail } = entry;
    if (kind === "agent") {
      return (
        <div className="entry agent">
          <Markdown text={text} />
        </div>
      );
    }
    if (kind === "person") {
      return (
        <div className="entry person">
          {/* The question this answers. */}
          {detail && <small className="asked">{detail}</small>}
          <PersonText text={text} />
          {status === "running" && <small className="waits">Waits until this step is done</small>}
        </div>
      );
    }
    return (
      <div className={`entry ${kind} ${status}`}>
        {text}
        {detail && <span className="detail"> {detail}</span>}
      </div>
    );
  },
  (before, after) =>
    before.entry === after.entry ||
    (before.entry.id === after.entry.id &&
      before.entry.kind === after.entry.kind &&
      before.entry.status === after.entry.status &&
      before.entry.text === after.entry.text &&
      before.entry.detail === after.entry.detail),
);

const DELIVERY = {
  sending: "Sending…",
  unconfirmed: "Your Mac has it, but the agent may not yet",
  sent: "Sent",
} as const;

export function OutgoingView({
  reply,
  locked,
  onRetry,
  onEdit,
}: {
  reply: OutgoingReply;
  locked: boolean;
  onRetry: (reply: OutgoingReply) => void;
  onEdit: (reply: OutgoingReply) => void;
}) {
  return (
    <div className="entry person">
      <div className="words">
        {reply.text}
        {reply.status !== "failed" && (
          <small className={reply.status === "unconfirmed" ? "waits" : "delivery"} role="status">
            {DELIVERY[reply.status]}
          </small>
        )}
      </div>
      {reply.status === "failed" && (
        <div className="not-sent" role="alert">
          <span>{reply.problem}</span>
          <button type="button" disabled={locked} onClick={() => onRetry(reply)}>
            Retry
          </button>
          <button type="button" onClick={() => onEdit(reply)}>
            Edit
          </button>
        </div>
      )}
    </div>
  );
}
