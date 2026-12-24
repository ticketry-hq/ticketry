import { useRemembered } from "../navigation/screenMemory";

/**
 * Whether the person stopped this run from here. The Mac has confirmed it, but
 * its board reports the end a moment later; until then the run reads as stopped.
 */
export function useStoppedHere(runId: string | null): [boolean, (value: boolean) => void] {
  return useRemembered(`stopped:${runId ?? ""}`, false);
}
