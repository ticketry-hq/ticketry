import {
  WorkTrackerTicketHistoryDocument,
  type WorkTrackerTicketHistoryQuery,
} from "../../../../features/work-items/generated/ticketHistory.documents";
import {
  compactWorktrackerId,
  publicWorktrackerId,
  publicWorktrackerTimestamp,
} from "../../../../shared/api/generatedWorktracker";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import type { Loaded, PhoneState } from "../../../data/phoneData";
import type { HistoryLine, TicketHistoryPage } from "./ticketData";
import { mapLoaded, useMacRead } from "./useMacRead";

type Entry = WorkTrackerTicketHistoryQuery["history"]["nodes"][number];
type States = ReadonlyMap<string, PhoneState>;

const FIELDS: Readonly<Record<string, string>> = {
  name: "Title",
  description: "Description",
  state_id: "State",
  parent_id: "Parent",
  issue_type_id: "Type",
};
const FILE = /^(?:design_file|attachment):/;
/** A description would fill the list. */
const LONGEST = 80;

const REMOVED = "a removed state";

/** A move is kept with the states' names of that day, so a later rename does not rewrite it. */
const nameThen = (value: unknown) =>
  typeof value === "string" && value !== "Removed state" ? value : REMOVED;

/** Between two Macs a state goes by its id. */
const stateName = (value: unknown, states: States) =>
  (typeof value === "string" && states.get(publicWorktrackerId(value))?.name) || REMOVED;

function shown(field: string, value: unknown, states: States): string {
  if (field === "state_id") return stateName(value, states);
  if (value === null || value === undefined || value === "") return "nothing";
  const text = typeof value === "string" ? value : JSON.stringify(value);
  return `“${text.length > LONGEST ? `${text.slice(0, LONGEST)}…` : text}”`;
}

function sentence({ kind, field, winningValue, replacedValue }: Entry, states: States): string {
  if (kind === "state_move") return `Moved from ${nameThen(replacedValue)} to ${nameThen(winningValue)}`;
  const isFile = FILE.test(field);
  const name = isFile ? field.replace(FILE, "") : FIELDS[field] ?? field.replace(/_/g, " ");
  if (kind === "file_too_large") return `${name} stayed on its Mac, because it is larger than 50 MB`;
  // Two Macs changed the same thing, and one of them won.
  return isFile || /_id$/.test(field) && field !== "state_id"
    ? `${name} was changed on two Macs, and one was kept`
    : `${name} was changed on two Macs. Kept ${shown(field, winningValue, states)}, not ${shown(field, replacedValue, states)}`;
}

export function historyLine(entry: Entry, states: States): HistoryLine {
  return {
    id: entry.id,
    at: publicWorktrackerTimestamp(entry.occurredAt),
    text: sentence(entry, states),
    by: [entry.winningPersonLabel, entry.winningMacName].filter(Boolean).join(" on ") || null,
  };
}

export function useTicketHistory(
  ticketChanges: ChangeSignal,
  ticketId: string,
  limit: number,
  states: States,
): Loaded<TicketHistoryPage> {
  const loaded = useMacRead({
    document: WorkTrackerTicketHistoryDocument,
    variables: { issueId: compactWorktrackerId(ticketId), limit },
    ticketId,
    ticketChanges,
  });
  return mapLoaded(loaded, ({ history }) => ({
    lines: history.nodes.map((entry) => historyLine(entry, states)),
    hasOlder: history.pageInfo.hasNextPage,
  }));
}
