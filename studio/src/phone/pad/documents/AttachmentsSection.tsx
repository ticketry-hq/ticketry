import { formatBytes } from "../../../shared/utilities/display";
import type { PhoneTicket } from "../../data/phoneData";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { usePadData } from "../data/padData";
import { DidNotLoad } from "./DidNotLoad";
import { FileRow } from "./FileRow";
import "./documents.css";

/** Details: what is attached to the ticket. */
export function AttachmentsSection({ ticket }: { ticket: PhoneTicket }) {
  const attachments = usePadData().documents.useAttachments(ticket.id);
  const { locked, showSheet } = usePhoneShell();
  if (attachments.status === "loading" || (attachments.status === "ready" && attachments.value.length === 0)) return null;
  return (
    <section aria-label="Attachments">
      <h2 className="h">Attachments</h2>
      {attachments.status === "failed" ? (
        <DidNotLoad what="The attachments" message={attachments.message} />
      ) : (
        <ul className="attachments">
          {attachments.value.map((attachment) => (
            <li key={attachment.id}>
              <FileRow
                name={attachment.name}
                details={details(attachment.size, attachment.opens !== null)}
                onOpen={attachment.opens && (() =>
                  showSheet({ kind: "panel", panel: { part: "documents", name: "attachment", attachment } }))}
              />
              <button
                type="button"
                className="tool"
                aria-label={`Remove ${attachment.name}…`}
                disabled={locked}
                onClick={() => showSheet({
                  kind: "panel",
                  panel: { part: "documents", name: "remove", ticketId: ticket.id, attachment },
                })}
              >
                Remove…
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

const details = (size: number | null, opens: boolean) =>
  [size === null ? null : formatBytes(size), opens ? null : "Opens only on your Mac"].filter(Boolean).join(" · ");
