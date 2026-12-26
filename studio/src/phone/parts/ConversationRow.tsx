import type { PhoneConversation } from "../data/phoneData";
import { agentName } from "./agentName";
import { ENDED_WORDS, isWaiting } from "./boardSelectors";
import { usePhoneShell } from "./phoneShellContext";
import { Since } from "./relativeTime";
import { conversationSubject, subjectPlace } from "./runSubject";
import { RunChip } from "./TicketRow";

/** Its status in words: the run's own while it is live, then how it ended. */
export function ConversationChip({ conversation: { run, ended } }: { conversation: PhoneConversation }) {
  return ended ? <span className={`chip over ${ended}`}>{ENDED_WORDS[ended]}</span> : <RunChip run={run} />;
}

/** One conversation in any list. It always opens its chat. */
export function ConversationRow({
  conversation,
  showModule = false,
  inNow = false,
}: {
  conversation: PhoneConversation;
  showModule?: boolean;
  inNow?: boolean;
}) {
  const { board, open } = usePhoneShell();
  const { run, title, moduleId, ended, outsideActivity } = conversation;
  const module = board.moduleById.get(moduleId);
  const highlighted = inNow && !ended && isWaiting(run);
  return (
    <div className={highlighted ? "item wait" : "item"}>
      <button
        type="button"
        className="main"
        onClick={() => open(subjectPlace(conversationSubject(conversation)))}
      >
        <b>{title}</b>
        <small>
          <span className={`agent-name ${run.agent}`}>{agentName(run.agent)}</span>
          {showModule && module && ` · ${module.name}`}
          {(ended || run.label !== "starting") && (
            <>
              {" · "}
              <Since at={run.since} />
            </>
          )}
          {run.otherMac && ` · on ${run.otherMac}`}
          {outsideActivity && <span className="outside"> · Active outside Ticketry</span>}
        </small>
      </button>
      <ConversationChip conversation={conversation} />
    </div>
  );
}
