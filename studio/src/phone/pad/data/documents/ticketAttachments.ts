import { useMemo } from "react";

import {
  DeleteWorkTrackerAttachmentDocument,
  WorkTrackerAttachmentsDocument,
} from "../../../../features/work-items/generated/workItems.documents";
import { compactWorktrackerId, publicWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { createWhenLive, done } from "../../../data/actions/whenLive";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import type { Connection } from "../../../data/phoneData";
import type { PhoneLink } from "../../../link/phoneLink";
import { mapLoaded, useMacRead } from "../ticket/useMacRead";
import { attachmentOpens } from "./attachmentKind";
import type { DocumentsData } from "./documentsData";

/** The `documentUrl` folder that holds every attachment, by its id. */
const ATTACHMENTS = "attachments";

export function readTicketAttachments(
  link: PhoneLink,
  fileChanges: ChangeSignal,
): DocumentsData["useAttachments"] {
  return function useAttachments(ticketId) {
    const rows = useMacRead({
      document: WorkTrackerAttachmentsDocument,
      variables: { issueId: compactWorktrackerId(ticketId) },
      ticketId,
      ticketChanges: fileChanges,
    });
    const nodes = rows.status === "ready" ? rows.value.attachments.nodes : null;
    const value = useMemo(() => (nodes ?? []).map((row) => {
      const id = publicWorktrackerId(row.id);
      return {
        id,
        version: null,
        address: link.documentUrl(ATTACHMENTS, id),
        name: row.filename,
        size: row.size,
        opens: attachmentOpens(row.filename, row.mime_type, row.size),
      };
    }), [nodes]);
    return mapLoaded(rows, () => value);
  };
}

export function attachmentRemoval(
  connection: () => Connection,
  fileChanges: ChangeSignal,
): DocumentsData["removeAttachment"] {
  const whenLive = createWhenLive(connection);
  return async ({ ticketId, attachmentId }) => {
    const result = await whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: DeleteWorkTrackerAttachmentDocument,
        variables: { id: compactWorktrackerId(attachmentId) },
      });
      return done;
    });
    // Also without an answer: the list then shows what became of it.
    fileChanges.emit(ticketId);
    return result;
  };
}
