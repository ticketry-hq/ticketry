import {
  UpdateWorkTrackerWorkItemDetailsDocument,
  WorkTrackerWorkItemDocument,
} from "../../../../features/work-items/generated/workItems.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import type { WhenLive } from "../../../data/actions/whenLive";
import type { TextDraft } from "../../../parts/unsentText";
import type { MacText, SaveTextResult } from "../../editor/TextEditor";
import { editMessage } from "./ticketWriteMessages";

/** The ticket as the Mac has it at this moment. */
export async function readTicketNow(ticketId: string) {
  const { data } = await studioApolloClient().query({
    query: WorkTrackerWorkItemDocument,
    variables: { id: compactWorktrackerId(ticketId) },
    fetchPolicy: "network-only",
    context: { queryDeduplication: false },
  });
  return data?.work_item.nodes[0] ?? null;
}

/**
 * Saves a description, unless the Mac's is no longer the one the draft started
 * from. The Mac has no guard of its own, so a change between this read and the
 * write can still be lost, as on the Mac itself.
 */
export async function describeTicket(
  whenLive: WhenLive,
  { ticketId, draft }: { ticketId: string; draft: TextDraft },
): Promise<SaveTextResult> {
  const result = await whenLive<MacText | null>(async () => {
    const now = await readTicketNow(ticketId);
    if (!now) return { ok: false, message: "This ticket is no longer on your Mac." };
    // The answer to an earlier try was lost, or the same words were typed there.
    if (now.description === draft.text) return { ok: true, value: null };
    if (now.description !== draft.startedFrom) {
      return { ok: true, value: { text: now.description, version: null } };
    }
    await studioApolloClient().mutate({
      mutation: UpdateWorkTrackerWorkItemDetailsDocument,
      variables: { id: compactWorktrackerId(ticketId), description: draft.text },
    });
    return { ok: true, value: null };
  }, editMessage);
  if (!result.ok) return { ok: false, message: result.message };
  return result.value ? { ok: false, changed: result.value } : { ok: true };
}
