import { parseFindingLocation } from "../../../../features/work-items/findingLocation";
import {
  WorkTrackerReviewFindingsDocument,
  type WorkTrackerReviewFindingsQuery,
} from "../../../../features/work-items/generated/workItems.documents";
import { compactWorktrackerId, publicWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import type { PhoneCatalog } from "../../../data/board/phoneCatalog";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import type { Loaded, PhoneBoard } from "../../../data/phoneData";
import { isFinishedState } from "../../../parts/boardSelectors";
import type { Finding } from "./ticketData";
import { mapLoaded, useMacRead } from "./useMacRead";

type Row = WorkTrackerReviewFindingsQuery["findings"]["nodes"][number];

/** A Story in Review; an agent files what it finds there as Implementation sub-tickets. */
export function hasReview(board: PhoneBoard | null, catalog: PhoneCatalog | null, ticketId: string): boolean {
  const ticket = board?.ticketById.get(ticketId);
  return !!ticket
    && board?.stateById.get(ticket.stateId)?.name === "Review"
    && catalog?.types.find(({ id }) => id === ticket.typeId)?.name === "Story";
}

export function findingOf(row: Row, board: PhoneBoard, projectKey: string): Finding {
  const state = row.state_id ? board.stateById.get(publicWorktrackerId(row.state_id)) : undefined;
  return {
    id: publicWorktrackerId(row.id),
    key: `${projectKey}-${row.sequence_id}`,
    name: row.name,
    state: state ?? null,
    location: parseFindingLocation(row.description),
    queued: state?.name === "Implement",
    settled: isFinishedState(state),
  };
}

export function useReviewFindings(
  ticketChanges: ChangeSignal,
  ticketId: string,
  board: PhoneBoard | null,
  catalog: PhoneCatalog | null,
): Loaded<readonly Finding[]> | null {
  const applies = hasReview(board, catalog, ticketId);
  const loaded = useMacRead({
    document: WorkTrackerReviewFindingsDocument,
    variables: { parentId: compactWorktrackerId(ticketId) },
    ticketId,
    ticketChanges,
    // A finding that is new, moved or gone changes the list too.
    refreshKey: (board?.childrenOf.get(ticketId) ?? []).map(({ id, stateId }) => id + stateId).join(),
    skip: !applies,
  });
  if (!applies || !board || !catalog) return null;
  const findingType = catalog.types.find(({ name }) => name === "Implementation")?.id;
  return mapLoaded(loaded, ({ findings }) => findings.nodes
    .filter((row) => publicWorktrackerId(row.issue_type_id) === findingType)
    .map((row) => findingOf(row, board, catalog.projectKey)));
}
