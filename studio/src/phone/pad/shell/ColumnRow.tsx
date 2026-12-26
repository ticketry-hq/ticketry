import type { ReactNode } from "react";

import type { PhoneConversation, PhoneTicket } from "../../data/phoneData";
import { placeTicketId } from "../../navigation/navigationStack";
import { agentName } from "../../parts/agentName";
import { isWaiting } from "../../parts/boardSelectors";
import { ConversationChip } from "../../parts/ConversationRow";
import { isPendingRun } from "../../parts/pendingStarts";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Since } from "../../parts/relativeTime";
import { RunChip, TicketKey } from "../../parts/TicketRow";
import { usePadShell } from "./padShellContext";

function Row({
  name,
  details,
  chip,
  waits,
  chosen,
  className = "",
  onOpen,
}: {
  name: string;
  details: ReactNode;
  chip: ReactNode;
  waits: boolean;
  chosen: boolean;
  className?: string;
  onOpen: () => void;
}) {
  return (
    <button
      type="button"
      className={["column-row", waits && "wait", chosen && "chosen", className].filter(Boolean).join(" ")}
      aria-current={chosen || undefined}
      onClick={onOpen}
    >
      <span className="grow">
        <b>{name}</b>
        <small>{details}</small>
      </span>
      {chip}
    </button>
  );
}

export function TicketColumnRow({
  ticket,
  showModule = false,
  isChild = false,
  isLink = false,
}: {
  ticket: PhoneTicket;
  showModule?: boolean;
  isChild?: boolean;
  /** Inside the work area: opening it is a step, with a way back. */
  isLink?: boolean;
}) {
  const { board } = usePhoneShell();
  const { place, pick, openTicket, ticketPlace } = usePadShell();
  const run = board.runByTicket.get(ticket.id);
  const module = showModule && ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  return (
    <Row
      name={ticket.name}
      details={
        <>
          <TicketKey ticket={ticket} />
          {module && ` · ${module.name}`}
          {run && !isPendingRun(run) && run.label !== "starting" && (
            <>
              {" · "}
              <Since at={run.since} />
            </>
          )}
          {run?.otherMac && ` · on ${run.otherMac}`}
        </>
      }
      chip={run && <RunChip run={run} />}
      waits={!!run && isWaiting(run)}
      chosen={placeTicketId(place) === ticket.id}
      className={isChild ? "child" : ""}
      onOpen={() => (isLink ? openTicket(ticket.id) : pick(ticketPlace(ticket.id)))}
    />
  );
}

export function ConversationColumnRow({
  conversation,
  showModule = false,
}: {
  conversation: PhoneConversation;
  showModule?: boolean;
}) {
  const { board } = usePhoneShell();
  const { place, pick } = usePadShell();
  const { id, title, run, ended, moduleId, outsideActivity } = conversation;
  const module = showModule ? board.moduleById.get(moduleId) : undefined;
  return (
    <Row
      name={title}
      details={
        <>
          <span className={`agent-name ${run.agent}`}>{agentName(run.agent)}</span>
          {module && ` · ${module.name}`}
          {(ended || run.label !== "starting") && (
            <>
              {" · "}
              <Since at={run.since} />
            </>
          )}
          {run.otherMac && ` · on ${run.otherMac}`}
          {outsideActivity && <span className="outside"> · Active outside Ticketry</span>}
        </>
      }
      chip={<ConversationChip conversation={conversation} />}
      waits={!ended && isWaiting(run)}
      chosen={place.screen === "conversation" && place.runId === id}
      onOpen={() => pick({ screen: "conversation", runId: id })}
    />
  );
}
