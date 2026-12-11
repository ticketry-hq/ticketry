import type { BoardJournalNotices, BoardSharingStatus } from "../../runtime/boardSharing";
import {
  expiredJoinText, finishingJoinText, finishingSource, historyKeptText, joiningHistoryText, removedHistoryText,
} from "./boardSyncNoticeText";

type Reason = BoardJournalNotices["historyKeptFor"][number]["reason"];

const unnamed: Record<Reason, string> = {
  "catching-up": "a Mac that has not synced yet",
  joining: "a Mac that is joining",
  removed: "a removed Mac",
};

/** This Mac's join progress and the Macs it keeps board history for. */
export function BoardJournalStatus({ state, macs }: {
  state: BoardSharingStatus;
  macs: ReadonlyArray<{ id: string; name: string }>;
}) {
  const journal = state.journal;
  const name = (id: string) => macs.find((mac) => mac.id === id)?.name;
  const named = (id: string, reason: Reason) => {
    const known = name(id);
    if (!known) return unnamed[reason];
    return reason === "removed" ? `${known} (removed)` : known;
  };
  const source = finishingSource(journal);
  const kept = (reason: Reason) => state.enabled
    ? Array.from(new Set((journal?.historyKeptFor ?? [])
      .filter((entry) => entry.reason === reason)
      .map((entry) => named(entry.macId, reason))))
    : [];
  const [catchingUp, joining, removed] = [kept("catching-up"), kept("joining"), kept("removed")];
  const lines = [
    journal?.join?.state === "expired" && !state.enabled && expiredJoinText,
    source && state.enabled && finishingJoinText(name(source) ?? "the Mac you joined through"),
    catchingUp.length > 0 && historyKeptText(catchingUp),
    joining.length > 0 && joiningHistoryText(joining),
    removed.length > 0 && removedHistoryText(removed),
  ].filter((line): line is string => Boolean(line));
  if (!lines.length) return null;
  return <div role="status" aria-label="Board history" className="space-y-1">
    {lines.map((line) => <p key={line}>{line}</p>)}
  </div>;
}
