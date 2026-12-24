import { useEffect, useState } from "react";
import { studioRuntime } from "../../runtime";
import type { WaitingLaunch } from "../../runtime/launchOptions";
import type { WorkItem } from "../../shared/api/types";

const LOOK_AGAIN_MS = 30_000;

/** Rust may send an identity without its hyphens. */
const compact = (id: string) => id.replace(/-/g, "");

/** An automatic start of this ticket's stage held for its model or Mac. */
export function useWaitingLaunch(task: WorkItem, settled: unknown): WaitingLaunch | null {
  const [waiting, setWaiting] = useState<{ issueId: string; launch: WaitingLaunch } | null>(null);
  const [look, setLook] = useState(0);

  useEffect(() => {
    const runtime = studioRuntime().launchOptions;
    if (!runtime) return;
    let current = true;
    let again: ReturnType<typeof setTimeout> | undefined;
    void runtime.waiting(task.id).then(
      (launch) => {
        if (!current) return;
        setWaiting(launch ? { issueId: task.id, launch } : null);
        // Something held clears on its own, so only then is it watched.
        if (launch) again = setTimeout(() => setLook((count) => count + 1), LOOK_AGAIN_MS);
      },
      () => undefined,
    );
    return () => {
      current = false;
      clearTimeout(again);
    };
  }, [look, settled, task.id, task.state, task.updated_at]);

  return waiting?.issueId === task.id && compact(waiting.launch.stateId) === compact(task.state ?? "")
    ? waiting.launch : null;
}
