import { agentName } from "../../parts/agentName";
import { MoreIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Since } from "../../parts/relativeTime";
import { conversationSubject } from "../../parts/runSubject";
import { RunChip } from "../../parts/TicketRow";
import { AgentBody, AgentMessage, useAgentStanding } from "../../screens/agent/AgentBody";
import { useConversationAgent } from "../../screens/agent/agentOnScreen";
import type { PhoneConversation } from "../../data/phoneData";

/** A chat that belongs to the module alone. */
export function ConversationWork({ runId }: { runId: string }) {
  const { conversation, live } = useConversationAgent(runId);
  return conversation
    ? <Conversation conversation={conversation} live={live} />
    : <AgentMessage text="This conversation is no longer on the list." />;
}

function Conversation({ conversation, live }: { conversation: PhoneConversation; live: boolean }) {
  const { board, locked, showSheet } = usePhoneShell();
  const subject = conversationSubject(conversation);
  const { id, title, run, moduleId } = conversation;
  const { status, over, hasMore } = useAgentStanding(subject, run, live);
  return (
    <>
      <header className="work-head">
        <div className="grow">
          <small>
            {board.moduleById.get(moduleId)?.name} › Conversation with {agentName(run.agent)}
            {" · "}
            {over ?? <><RunChip run={run} /> {run.label !== "starting" && <Since at={run.since} />}</>}
          </small>
          <h1>{title}</h1>
        </div>
        {hasMore && status === "live" && (
          <button
            type="button"
            className="tool"
            disabled={locked}
            onClick={() => showSheet({ kind: "rename", conversationId: id })}
          >
            Rename
          </button>
        )}
        {hasMore && (
          <button
            type="button"
            className="tool icon"
            aria-label="More actions"
            onClick={() => showSheet({ kind: "more", run })}
          >
            <MoreIcon />
          </button>
        )}
      </header>
      <AgentBody subject={subject} run={run} status={status} />
    </>
  );
}
