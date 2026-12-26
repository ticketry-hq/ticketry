import { usePhoneData, type PhoneTicket } from "../../../data/phoneData";
import { useRemembered } from "../../../navigation/screenMemory";
import { deviceWord } from "../../../parts/device";
import { Markdown } from "../../../parts/markdown";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { usePadData } from "../../data/padData";
import { TextEditor } from "../../editor/TextEditor";
import { hasChanges, useTextDraft } from "../../editor/useTextDraft";
import { descriptionDraftKey } from "../draftKeys";

/** What the ticket says, and the editor for it. A draft left behind says that it is there. */
export function DescriptionSection({ ticket }: { ticket: PhoneTicket }) {
  const phone = usePhoneData();
  const { describe } = usePadData().ticket;
  const { locked } = usePhoneShell();
  const detail = phone.useTicketDetail(ticket.id);
  const key = descriptionDraftKey(ticket.id);
  const [draft] = useTextDraft(key);
  // Remembered above the layouts, so that turning the iPad does not close the editor.
  const [editing, setEditing] = useRemembered(`editing:${key}`, false);
  const unsaved = hasChanges(draft);

  if (detail.status !== "ready") {
    return (
      <section aria-label="Description">
        <h2 className="h">Description</h2>
        {detail.status === "loading" ? (
          <p className="p mut">Loading…</p>
        ) : (
          <p className="p">
            The description did not load. {detail.message}{" "}
            <button type="button" className="inline" onClick={phone.retry}>Try again</button>
          </p>
        )}
        {unsaved && <p className="warn">Your unsaved words are kept until it loads.</p>}
      </section>
    );
  }

  const { description } = detail.value;
  if (editing) {
    return (
      <>
        <h2 className="h">Description</h2>
        <TextEditor
          draftKey={key}
          label="Description"
          mac={{ text: description, version: null }}
          save={(next) => describe({ ticketId: ticket.id, draft: next })}
          onDone={() => setEditing(false)}
        />
      </>
    );
  }
  return (
    <section aria-label="Description">
      <div className="section-head">
        <h2 className="h">Description</h2>
        <button
          type="button"
          className="inline"
          disabled={locked && !unsaved}
          onClick={() => setEditing(true)}
        >
          {unsaved ? "Continue editing" : "Edit"}
        </button>
      </div>
      {unsaved && (
        <p className="warn">You changed this and did not save it. Your words are kept on this {deviceWord()}.</p>
      )}
      {description.trim() ? <Markdown text={description} /> : <p className="p mut">No details yet.</p>}
    </section>
  );
}
