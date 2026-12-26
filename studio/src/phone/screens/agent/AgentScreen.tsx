import type { PhoneRun } from "../../data/phoneData";
import type { AgentPlace } from "../../navigation/navigationStack";
import { BackIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { conversationSubject, ticketSubject, type RunSubject } from "../../parts/runSubject";
import { ToastPlace } from "../../parts/toast";
import { AgentBody, AgentMessage, useAgentStanding } from "./AgentBody";
import { AgentHeader } from "./AgentHeader";
import { useConversationAgent, useTicketAgent } from "./agentOnScreen";

/** One agent, on a ticket or in a conversation. */
export function AgentScreen({ place }: { place: AgentPlace }) {
  return place.screen === "agent"
    ? <TicketAgent ticketId={place.ticketId} />
    : <ConversationAgent runId={place.runId} />;
}

function TicketAgent({ ticketId }: { ticketId: string }) {
  const { board } = usePhoneShell();
  const { run, live } = useTicketAgent(ticketId);
  const ticket = board.ticketById.get(ticketId);
  return ticket
    ? <Agent subject={ticketSubject(ticket)} run={run} live={live} />
    : <Gone text="This ticket is no longer on the board." />;
}

function ConversationAgent({ runId }: { runId: string }) {
  const { conversation, live } = useConversationAgent(runId);
  return conversation ? (
    <Agent subject={conversationSubject(conversation)} run={conversation.run} live={live} />
  ) : (
    <Gone text="This conversation is no longer on the list." />
  );
}

function Agent({ subject, run, live }: { subject: RunSubject; run: PhoneRun | null; live: boolean }) {
  const { status, over, hasMore } = useAgentStanding(subject, run, live);
  return (
    <>
      <AgentHeader subject={subject} run={run} over={over} hasMore={hasMore} />
      <ToastPlace at="top" />
      <AgentBody subject={subject} run={run} status={status} />
    </>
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
      <AgentMessage text={text} />
    </>
  );
}
