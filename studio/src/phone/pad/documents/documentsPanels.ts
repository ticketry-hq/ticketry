import type { PadAttachment } from "../data/documents/documentsData";

/** The sheets of this part. Each has `part: "documents"` and a `name`. */
export type DocumentsPanel =
  | { readonly part: "documents"; readonly name: "attachment"; readonly attachment: PadAttachment }
  | {
      readonly part: "documents";
      readonly name: "remove";
      readonly ticketId: string;
      readonly attachment: PadAttachment;
    };
