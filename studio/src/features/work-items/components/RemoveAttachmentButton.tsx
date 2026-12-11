import { dialog, toast } from "../../../state/clientStore";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import type { Attachment } from "../../../shared/api/types";
import { declareMutation, refreshRead, useDeclaredMutation } from "../../../shared/apollo/declaredMutation";
import { DeleteWorkTrackerAttachmentDocument, WorkTrackerAttachmentsDocument } from "../generated/workItems.documents";

const removeAttachment = declareMutation({
  document: DeleteWorkTrackerAttachmentDocument,
  variables: (attachment: Attachment) => ({ id: compactWorktrackerId(attachment.id) }),
  root: "delete_attachment",
  refresh: (attachment) => [
    refreshRead(WorkTrackerAttachmentsDocument, { issueId: compactWorktrackerId(attachment.issue) }),
  ],
});

export function RemoveAttachmentButton({ attachment }: { attachment: Attachment }) {
  const remove = useDeclaredMutation(removeAttachment);
  async function confirmRemoval() {
    const confirmed = await dialog.confirm({
      title: "Remove attachment",
      body: `Remove “${attachment.filename}” from this ticket?`,
      confirmLabel: "Remove",
      danger: true,
    });
    if (confirmed) remove.mutate(attachment, {
      onError: () => toast.error("Could not remove the attachment. Try again."),
    });
  }
  return (
    <button
      type="button"
      aria-label={`Remove ${attachment.filename}`}
      className="shrink-0 px-2 py-1.5 text-xs text-text-muted hover:text-text-primary disabled:opacity-50"
      disabled={remove.isPending}
      onClick={() => { void confirmRemoval(); }}
    >
      Remove
    </button>
  );
}
