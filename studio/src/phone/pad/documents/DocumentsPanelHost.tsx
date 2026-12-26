import { AttachmentSheet } from "./AttachmentSheet";
import type { DocumentsPanel } from "./documentsPanels";
import { RemoveAttachmentSheet } from "./RemoveAttachmentSheet";

export default function DocumentsPanelHost({ panel }: { panel: DocumentsPanel }) {
  switch (panel.name) {
    case "attachment": return <AttachmentSheet attachment={panel.attachment} />;
    case "remove": return <RemoveAttachmentSheet ticketId={panel.ticketId} attachment={panel.attachment} />;
  }
}
