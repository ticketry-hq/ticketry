import type { PhoneTicket } from "../../data/phoneData";
import { AgentMessage } from "../../screens/agent/AgentBody";
import { DesignDocument } from "./DesignDocument";
import { DidNotLoad } from "./DidNotLoad";
import { LostDocument } from "./LostDocument";
import { MarkdownDocument } from "./MarkdownDocument";
import { useDocumentsOf } from "./useTicketDocuments";
import "./documents.css";

/** The open document's tab. */
export default function DocumentView({ ticket, documentId }: { ticket: PhoneTicket; documentId: string }) {
  const documents = useDocumentsOf(ticket);
  if (documents.status === "loading") return <AgentMessage text="Loading…" />;
  if (documents.status === "failed") {
    return (
      <main className="screen" tabIndex={-1}>
        <DidNotLoad what="The documents" message={documents.message} />
      </main>
    );
  }
  const document = documents.value.find(({ id }) => id === documentId);
  if (!document) return <LostDocument key={documentId} documentId={documentId} />;
  return document.kind === "markdown"
    ? <MarkdownDocument key={document.id} ticket={ticket} document={document} />
    : <DesignDocument key={document.id} document={document} />;
}
