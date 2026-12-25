import type { PhoneConversation } from "../data/phoneData";
import { useRemembered } from "../navigation/screenMemory";

/**
 * Whether the person stopped this run from here. The Mac has confirmed it, but
 * its board reports the end a moment later; until then the run reads as stopped.
 */
export function useStoppedHere(runId: string | null): [boolean, (value: boolean) => void] {
  return useRemembered(`stopped:${runId ?? ""}`, false);
}

/** Whether closing a conversation would still stop its agent. A failed step has not ended it. */
export function useConversationIsLive({ id, ended }: PhoneConversation): boolean {
  const [stoppedHere] = useStoppedHere(id);
  return !ended && !stoppedHere;
}
