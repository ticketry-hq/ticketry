import { newSaveOperationId, saveDocument as saveOnMac } from "../../../../features/documents/documentSave";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { failureMessage, graphQlCode, isRefusal, notConnectedMessage } from "../../../data/actions/refusalMessages";
import type { Connection } from "../../../data/phoneData";
import type { DocumentsData, DocumentSave } from "./documentsData";
import { readFileText, type FileTexts } from "./fileTexts";

const refused = (message: string) => ({ ok: false, message }) as const;
const SAVED: DocumentSave = { ok: true, value: undefined };
const NOT_SAVED = "Your Mac did not answer. Your words are kept here. Save again; it cannot save them twice.";
const REFUSALS: Readonly<Record<string, string>> = {
  document_save_not_found: "This file is no longer on your Mac. Your words are kept here.",
  document_save_write_failed: "Your Mac could not write the file. Your words are kept here.",
  document_save_storage_failed: "Your Mac could not write the file. Your words are kept here.",
  document_save_operation_busy: "Your Mac is still saving this. Try again in a moment.",
};
/** Somebody else wrote the file while it was being saved. */
const LOST_THE_RACE = "document_save_external_conflict";

/** The list's mark of a file, so words that are already here are not read again. */
function noteVersion(documentId: string, digest: string): void {
  const { cache } = studioApolloClient();
  cache.modify({
    id: cache.identify({ __typename: "DesignDocuments", id: documentId }),
    fields: { contentDigest: () => digest },
  });
}

/**
 * Saves a Markdown file over the version it was edited from. The words keep
 * their operation id until the Mac has said how it went, so a retry after a
 * lost answer is the same save, not another one.
 */
export function documentSaving(
  connection: () => Connection,
  texts: Pick<FileTexts, "put">,
): DocumentsData["saveDocument"] {
  const unanswered = new Map<string, { version: string; text: string; operationId: string }>();

  return async ({ file, text, version }) => {
    const offline = notConnectedMessage(connection());
    if (offline) return refused(offline);
    const last = unanswered.get(file.id);
    const intent = last?.version === version && last.text === text
      ? last
      : { version, text, operationId: newSaveOperationId() };
    unanswered.set(file.id, intent);

    /** The Mac has said how it went, and this is what the file holds now. */
    const settled = (holds: string, digest: string) => {
      unanswered.delete(file.id);
      texts.put(file.address, { text: holds, version: digest });
      noteVersion(file.id, digest);
    };
    const saved = (digest: string): DocumentSave => {
      settled(text, digest);
      return SAVED;
    };
    /** What the file holds now decides: these words, someone else's, or still the old ones. */
    const compared = async (otherwise: DocumentSave): Promise<DocumentSave> => {
      const current = await readFileText(file.address).catch(() => null);
      if (!current?.version) return otherwise;
      if (current.text === text) return saved(current.version);
      if (current.version === version) return otherwise;
      settled(current.text, current.version);
      return { ok: false, changed: current };
    };

    try {
      const outcome = await saveOnMac({
        documentId: file.id, expectedDigest: version, content: text, operationId: intent.operationId,
      });
      if (outcome.saved) return saved(outcome.digest);
      return await compared(refused("The file changed on your Mac, and it did not answer with it. Try again."));
    } catch (error) {
      if (!isRefusal(error)) return compared(refused(NOT_SAVED));
      const code = graphQlCode(error);
      if (code === LOST_THE_RACE) return compared(refused("The file changed on your Mac. Try again."));
      unanswered.delete(file.id);
      return refused((typeof code === "string" ? REFUSALS[code] : undefined) ?? failureMessage(error));
    }
  };
}
