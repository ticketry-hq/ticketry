import { useBoardSharingStatus } from "./boardSharingState";
import { finishingJoinText, finishingSource, peerNoticeText } from "./boardSyncNoticeText";
import { useBoardMacs } from "./useBoardMacs";

export function BoardSharingNotices() {
  const state = useBoardSharingStatus();
  const query = useBoardMacs(state.enabled);
  if (!state.enabled) return null;

  const macs = query.data?.boardMacs.nodes ?? [];
  // While a join is unfinished this Mac syncs only with its source, so the
  // other Macs are waiting, not unreachable.
  const source = finishingSource(state.journal);
  const sourceName = macs.find((mac) => mac.id === source)?.name ?? "the Mac you joined through";
  const notices = [
    ...(source ? [finishingJoinText(sourceName)] : []),
    ...macs
      .filter((mac) => !source || mac.id === source)
      .flatMap((mac) => peerNoticeText(state.peers[mac.id], mac.name) ?? []),
  ];
  const unique = Array.from(new Set(notices));

  return (
    <div role="status" aria-label="Board sync" className={unique.length ? "min-w-0 truncate" : "sr-only"}>
      {unique.length > 0 && <span title={unique.join(" ")}>{unique.join(" ")}</span>}
    </div>
  );
}
