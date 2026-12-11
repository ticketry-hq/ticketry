import { useEffect, useState } from "react";
import { studioRuntime } from "../../runtime";
import {
  unavailableBoardSharing,
  type BoardLinkReadiness,
  type BoardSharingStatus,
} from "../../runtime/boardSharing";
import { createApolloStore } from "../../shared/apollo/localState";

type BoardSharingHolding = { status: BoardSharingStatus | null };

const useBoardSharingStore = createApolloStore<BoardSharingHolding>(
  "board-sharing-status",
  () => ({ status: null }),
);

const selectStatus = (state: BoardSharingHolding) => state.status;

export function useBoardSharingStatus() {
  return useBoardSharingStore(selectStatus) ?? unavailableBoardSharing;
}

export function localBoardMac() {
  return useBoardSharingStore.getState().status?.localMacId;
}

/** Read local readiness while its Settings panel is open. */
export function useBoardSharingReadiness() {
  const runtime = studioRuntime();
  const read = runtime.readBoardSharingStatus;
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<{ attempt: number; readiness?: BoardLinkReadiness }>();
  useEffect(() => {
    if (!read) return;
    let active = true;
    void read().then(
      (status) => {
        if (!active) return;
        setResult({ attempt, readiness: status.readiness });
      },
      () => {
        if (!active) return;
        setResult({ attempt });
      },
    );
    return () => { active = false; };
  }, [read, attempt]);
  return {
    readsLocally: Boolean(read),
    loading: Boolean(read) && result?.attempt !== attempt,
    failed: Boolean(read) && result?.attempt === attempt && !result.readiness,
    readiness: read ? result?.readiness ?? unavailableBoardSharing.readiness : undefined,
    retry: () => setAttempt((value) => value + 1),
  };
}

export function BoardSharingConnection() {
  useEffect(() => {
    const runtime = studioRuntime().boardSharing;
    if (!runtime?.subscribe) return;
    let active = true;
    const stop = runtime.subscribe((status) => {
      if (active) useBoardSharingStore.setState({ status });
    });
    return () => {
      active = false;
      stop();
      useBoardSharingStore.setState({ status: null });
    };
  }, []);
  return null;
}
