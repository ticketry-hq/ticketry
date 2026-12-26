import { AgentMessage } from "../../screens/agent/AgentBody";
import { hasChanges, useTextDraft } from "../editor/useTextDraft";
import { documentDraftKey } from "./useTicketDocuments";

/** The file is gone from the Mac. Words the person had not saved to it are still theirs. */
export function LostDocument({ documentId }: { documentId: string }) {
  const [draft, setDraft] = useTextDraft(documentDraftKey({ id: documentId }));
  if (!draft || !hasChanges(draft)) return <AgentMessage text="This document is no longer on your Mac." />;
  return (
    <main className="screen lost-document" tabIndex={-1}>
      <p className="p">This document is no longer on your Mac. Here is what you had not saved. Copy what you need.</p>
      <textarea readOnly aria-label="Your unsaved words" value={draft.text} />
      <button type="button" className="tool danger" onClick={() => setDraft(null)}>Throw away</button>
    </main>
  );
}
