import type { PhoneTicket } from "../../data/phoneData";
import { usePadShell } from "../shell/padShellContext";
import { DidNotLoad } from "./DidNotLoad";
import { FileRow } from "./FileRow";
import { useDocumentsOf } from "./useTicketDocuments";
import "./documents.css";

/** Details: the ticket's documents. */
export function DocumentsSection({ ticket }: { ticket: PhoneTicket }) {
  const documents = useDocumentsOf(ticket);
  const { showTab } = usePadShell();
  if (documents.status === "loading" || (documents.status === "ready" && documents.value.length === 0)) return null;
  return (
    <section aria-label="Documents">
      <h2 className="h">Documents</h2>
      {documents.status === "failed" ? (
        <DidNotLoad what="The documents" message={documents.message} />
      ) : (
        documents.value.map((document) => (
          <FileRow
            key={document.id}
            name={document.label}
            details={document.path}
            onOpen={() => showTab({ screen: "ticket", ticketId: ticket.id, documentId: document.id })}
          />
        ))
      )}
    </section>
  );
}
