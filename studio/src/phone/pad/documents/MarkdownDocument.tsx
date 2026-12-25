import type { PhoneTicket } from "../../data/phoneData";
import { placeKey } from "../../navigation/navigationStack";
import { useRemembered } from "../../navigation/screenMemory";
import { Markdown } from "../../parts/markdown";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { Screen } from "../../parts/Screen";
import type { PadDocument } from "../data/documents/documentsData";
import { usePadData } from "../data/padData";
import { TextEditor } from "../editor/TextEditor";
import { hasChanges, useTextDraft } from "../editor/useTextDraft";
import { NotRead } from "./NotRead";
import { documentDraftKey } from "./useTicketDocuments";

/** A Markdown file: formatted for reading, or its plain text in the editor. */
export function MarkdownDocument({ ticket, document }: { ticket: PhoneTicket; document: PadDocument }) {
  const { documents } = usePadData();
  const { locked } = usePhoneShell();
  const text = documents.useText(document);
  const draftKey = documentDraftKey(document);
  const [draft] = useTextDraft(draftKey);
  // Outlives a look at another tab, so the person comes back to where they were typing.
  const [editing, setEditing] = useRemembered(`editing:${draftKey}`, false);
  const place = placeKey({ screen: "ticket", ticketId: ticket.id, documentId: document.id });
  // Without the Mac's text there is still what the edit began with.
  const mac = text.status === "ready"
    ? text.value
    : draft && { text: draft.startedFrom, version: draft.version };

  if (editing && mac) {
    return (
      <Screen place={`${place}:edit`} className="work editing">
        <TextEditor
          draftKey={draftKey}
          label={document.path}
          mac={mac}
          save={(edited) => documents.saveDocument({
            file: document,
            text: edited.text,
            version: edited.version ?? "",
          })}
          onDone={() => setEditing(false)}
        />
      </Screen>
    );
  }
  const kept = hasChanges(draft);
  return (
    <>
      <div className="document-bar">
        <span className="grow">{document.path}</span>
        {kept && <small>Not saved yet</small>}
        <button
          type="button"
          className="tool"
          disabled={!mac || (locked && !kept)}
          onClick={() => setEditing(true)}
        >
          {kept ? "Continue editing" : "Edit"}
        </button>
      </div>
      <Screen place={place} ready={text.status === "ready"} className="work">
        {text.status === "loading" && <p className="p mut">Loading…</p>}
        {text.status === "failed" && <NotRead what="This document" message={text.message} />}
        {text.status === "ready" && (text.value.text.trim()
          ? <Markdown text={text.value.text} />
          : <p className="p mut">This document is empty.</p>)}
      </Screen>
    </>
  );
}
