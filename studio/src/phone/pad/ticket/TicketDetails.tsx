import { usePhoneData, type PhoneTicket } from "../../data/phoneData";
import { Screen } from "../../parts/Screen";
import { WorktreeSection } from "../changes/WorktreeSection";
import { AttachmentsSection } from "../documents/AttachmentsSection";
import { DocumentsSection } from "../documents/DocumentsSection";
import { BlockersSection } from "./details/BlockersSection";
import { DescriptionSection } from "./details/DescriptionSection";
import { EarlierRunsSection } from "./details/EarlierRunsSection";
import { FindingsSection } from "./details/FindingsSection";
import { HistorySection } from "./details/HistorySection";
import { StartBox } from "./details/StartBox";
import { SubTicketsSection } from "./details/SubTicketsSection";
import "./ticket-details.css";

/** Everything about a ticket that is not a document or a chat. Keyed by its ticket. */
export function TicketDetails({ ticket }: { ticket: PhoneTicket }) {
  const detail = usePhoneData().useTicketDetail(ticket.id);
  return (
    <Screen place={`ticket:${ticket.id}`} ready={detail.status !== "loading"} className="work ticket-details">
      <StartBox ticket={ticket} />
      <WorktreeSection ticket={ticket} />
      <DescriptionSection ticket={ticket} />
      <DocumentsSection ticket={ticket} />
      <SubTicketsSection ticket={ticket} />
      <FindingsSection ticket={ticket} />
      <AttachmentsSection ticket={ticket} />
      <BlockersSection ticket={ticket} />
      <EarlierRunsSection ticket={ticket} />
      <HistorySection ticket={ticket} />
    </Screen>
  );
}
