/** A ticket's documents and attachments: reading them over the link, and saving a Markdown file. */
import type { ActionFailure, ActionResult, Loaded, PhoneTicket } from "../../../data/phoneData";

/** One file on the Mac that this app may read. It is never kept on the device. */
export interface PadFile {
  readonly id: string;
  /** Where its bytes are, for a frame, an image or a read. It says nothing about the sign-in. */
  readonly address: string;
  /** The Mac's mark of its content. Null for an attachment, which never changes. */
  readonly version: string | null;
}

export interface PadDocument extends PadFile {
  readonly kind: "markdown" | "html";
  /** Inside the ticket's design folder. */
  readonly path: string;
  /** The tab's name. */
  readonly label: string;
}

export interface PadAttachment extends PadFile {
  readonly name: string;
  readonly size: number | null;
  /** How the app shows it, or null when it only names it. */
  readonly opens: "image" | "text" | "markdown" | "html" | null;
}

export interface FileText {
  readonly text: string;
  readonly version: string | null;
}

export type DocumentSave =
  | { readonly ok: true; readonly version: string }
  | ActionFailure
  /** Not saved: the Mac has these words by now. */
  | { readonly ok: false; readonly changed: FileText };

export interface DocumentsData {
  /** Follows the ticket's design folder. What was read stays while the Mac is gone. */
  useDocuments(ticket: Pick<PhoneTicket, "id" | "moduleId">): Loaded<readonly PadDocument[]>;
  useAttachments(ticketId: string): Loaded<readonly PadAttachment[]>;
  /** A file's content, read again when its version changes. */
  useText(file: PadFile): Loaded<FileText>;
  /** Writes `text` if the file still is `version`. Saving the same words again does nothing twice. */
  saveDocument(input: { file: PadFile; text: string; version: string }): Promise<DocumentSave>;
  removeAttachment(input: { ticketId: string; attachmentId: string }): Promise<ActionResult>;
}
