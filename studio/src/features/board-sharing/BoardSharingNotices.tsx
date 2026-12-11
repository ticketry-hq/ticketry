import { useBoardSharingStatus } from "./boardSharingState";
import { useBoardMacs } from "./useBoardMacs";

export function BoardSharingNotices() {
  const state = useBoardSharingStatus();
  const query = useBoardMacs(state.enabled);
  if (!state.enabled) return null;

  const notices = (query.data?.boardMacs.nodes ?? []).flatMap((mac) => {
    const status = state.peers[mac.id];
    switch (status?.kind) {
      case "unreachable":
        return [`${mac.name} is unreachable. Check that Ticketry is running there.`];
      case "version":
        return [`Board sync paused. Update Ticketry on ${status.updateMacName}.`];
      case "unqualified":
        return [`Restore the full-access link to ${mac.name} in T3 Code to resume board sync.`];
      default:
        return [];
    }
  });
  const unique = Array.from(new Set(notices));

  return (
    <div role="status" aria-label="Board sync" className={unique.length ? "min-w-0 truncate" : "sr-only"}>
      {unique.length > 0 && <span title={unique.join(" ")}>{unique.join(" ")}</span>}
    </div>
  );
}
