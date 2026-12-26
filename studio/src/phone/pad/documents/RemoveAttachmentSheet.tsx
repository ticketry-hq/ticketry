import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import { useSheetAction } from "../../sheets/useSheetAction";
import type { PadAttachment } from "../data/documents/documentsData";
import { usePadData } from "../data/padData";

export function RemoveAttachmentSheet({ ticketId, attachment }: { ticketId: string; attachment: PadAttachment }) {
  const { documents } = usePadData();
  const { board, locked, closeSheet, say } = usePhoneShell();
  const action = useSheetAction();
  const { name } = attachment;
  const title = `Remove “${name}”?`;
  const remove = () =>
    void action.run(
      `Remove “${name}”`,
      documents.removeAttachment({ ticketId, attachmentId: attachment.id }),
      (_, stillOpen) => {
        if (stillOpen) closeSheet();
        say("Attachment removed");
      },
    );
  return (
    <Sheet label={title}>
      <h2 className="sheet-title">{title}</h2>
      {action.problem ? (
        <p className="problem">{action.problem}</p>
      ) : (
        <p className="p">It leaves {board.ticketById.get(ticketId)?.key ?? "the ticket"} on your Mac too, for good.</p>
      )}
      <button type="button" className="btn stop" disabled={locked || action.busy} onClick={remove}>
        {action.busy ? "Removing…" : "Remove attachment"}
      </button>
      <button type="button" className="btn sec" onClick={closeSheet}>
        {action.busy ? "Close" : "Keep it"}
      </button>
    </Sheet>
  );
}
