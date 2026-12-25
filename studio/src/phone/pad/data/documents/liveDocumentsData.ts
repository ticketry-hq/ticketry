import { usePhoneSession } from "../../../data/phoneSession";
import type { LivePadOptions } from "../livePadData";
import type { DocumentsData } from "./documentsData";
import { createFileTexts } from "./fileTexts";
import { documentSaving } from "./saveDocument";
import { attachmentRemoval, readTicketAttachments } from "./ticketAttachments";
import { followTicketDocuments } from "./ticketDocuments";

export function liveDocumentsData({ link, session: { fileChanges } }: LivePadOptions): DocumentsData {
  const connection = () => usePhoneSession.getState().connection;
  const texts = createFileTexts(fileChanges);
  return {
    useDocuments: followTicketDocuments(link, fileChanges),
    useAttachments: readTicketAttachments(link, fileChanges),
    useText: texts.useText,
    saveDocument: documentSaving(connection, texts),
    removeAttachment: attachmentRemoval(connection, fileChanges),
  };
}
