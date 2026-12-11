import type { BoardJournalNotices, BoardPeerStatus } from "../../runtime/boardSharing";

/** What the footer says about one Board Mac, or nothing while it syncs. */
export function peerNoticeText(status: BoardPeerStatus | undefined, macName: string): string | null {
  switch (status?.kind) {
    case "unreachable":
      return `${macName} is unreachable. Check that Ticketry is running there.`;
    case "version":
      return `Board sync paused. Update Ticketry on ${status.updateMacName}.`;
    case "unqualified":
      return `Restore the full-access link to ${macName} in T3 Code to resume board sync.`;
    case "protected":
      return protectedText(macName);
    default:
      return null;
  }
}

export function protectedText(macName: string) {
  return `Sync with ${macName} stopped to protect deleted work. Remove ${macName}, then join the board again from ${macName}.`;
}

export function finishingJoinText(sourceName: string) {
  return `Finish joining through ${sourceName}. Keep Ticketry open on ${sourceName} until this Mac catches up.`;
}

export const expiredJoinText = "This join expired. Join the board again.";

function listed(names: readonly string[]) {
  return names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function historyKeptText(names: readonly string[]) {
  return `History kept for ${listed(names)} until ${names.length === 1 ? "it catches" : "they catch"} up.`;
}

export function joiningHistoryText(names: readonly string[]) {
  return `History kept for ${listed(names)} until ${names.length === 1 ? "it finishes" : "they finish"} joining.`;
}

export function removedHistoryText(names: readonly string[]) {
  return `History kept for ${listed(names)} until the other Macs catch up.`;
}

/** The Mac an unfinished join must sync through first. */
export function finishingSource(journal: BoardJournalNotices | undefined) {
  return journal?.join?.state === "finishing" ? journal.join.sourceMacId : undefined;
}
