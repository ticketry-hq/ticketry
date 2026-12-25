import { useSyncExternalStore } from "react";

import type { WorkState } from "../data/changes/gitWork";
import { usePadData } from "../data/padData";

/** What Git is doing, or how it ended, in one checkout. */
export function useGitWork(key: string): WorkState | null {
  const { git } = usePadData().changes;
  return useSyncExternalStore(git.subscribe, () => git.read(key));
}
