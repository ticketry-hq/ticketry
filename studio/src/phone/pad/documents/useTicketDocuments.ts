import type { PhoneTicket } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { PadDocument } from "../data/documents/documentsData";
import { usePadData } from "../data/padData";

export interface TicketDocument {
  readonly id: string;
  /** The tab's name: the file's own, without its folder. */
  readonly label: string;
}

const NONE: readonly TicketDocument[] = [];

/** The ticket's documents, as tabs. New files appear and deleted ones go by themselves. */
export function useTicketDocuments(ticketId: string): readonly TicketDocument[] {
  const { board } = usePhoneShell();
  const documents = useDocumentsOf(board.ticketById.get(ticketId) ?? { id: ticketId, moduleId: null });
  return documents.status === "ready" ? documents.value : NONE;
}

export const useDocumentsOf = (ticket: Pick<PhoneTicket, "id" | "moduleId">) =>
  usePadData().documents.useDocuments(ticket);

/** What the draft of one Markdown file is kept under. */
export const documentDraftKey = ({ id }: Pick<PadDocument, "id">) => `document:${id}`;
