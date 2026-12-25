import { useEffect } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { ActionsPanel } from "./panels/ActionsPanel";
import { BlockerPanel } from "./panels/BlockerPanel";
import { CancelFindingPanel } from "./panels/CancelFindingPanel";
import { DeletePanel } from "./panels/DeletePanel";
import { ParentPanel } from "./panels/ParentPanel";
import { ResumePanel } from "./panels/ResumePanel";
import { StartPanel } from "./panels/StartPanel";
import { SubTicketPanel } from "./panels/SubTicketPanel";
import { TypePanel } from "./panels/TypePanel";
import type { TicketPanel } from "./ticketPanels";
import "./ticket-panels.css";

/** Draws the one open sheet about a ticket. */
export default function TicketPanelHost({ panel }: { panel: TicketPanel }) {
  const { board, closeSheet } = usePhoneShell();
  const ticket = board.ticketById.get(panel.ticketId);
  // It left the board under the open sheet.
  const isGone = !ticket;
  useEffect(() => {
    if (isGone) closeSheet();
  }, [isGone, closeSheet]);
  if (!ticket) return null;
  switch (panel.name) {
    case "start": return <StartPanel ticket={ticket} firstMode={panel.mode} />;
    case "actions": return <ActionsPanel ticket={ticket} />;
    case "type": return <TypePanel ticket={ticket} />;
    case "parent": return <ParentPanel ticket={ticket} />;
    case "delete": return <DeletePanel ticket={ticket} />;
    case "sub-ticket": return <SubTicketPanel ticket={ticket} />;
    case "blocker": return <BlockerPanel ticket={ticket} />;
    case "cancel-finding": return <CancelFindingPanel panel={panel} />;
    case "resume": return <ResumePanel ticket={ticket} runId={panel.runId} agent={panel.agent} />;
  }
}
