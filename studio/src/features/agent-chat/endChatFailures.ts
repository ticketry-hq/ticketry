import { createApolloStore } from "../../shared/apollo/localState";

interface EndChatFailuresState {
  /** Why the last End of each run was refused, by run id. */
  failures: Readonly<Record<string, string>>;
  recordFailure: (runId: string, message: string) => void;
  clearFailure: (runId: string) => void;
}

/**
 * A refused End stays with its run, not with the control that showed it, so
 * moving the row selection away and back never makes "Not ended" disappear
 * while the chat is still live.
 */
export const useEndChatFailures = createApolloStore<EndChatFailuresState>(
  "end-chat-failures",
  (set) => ({
    failures: {},
    recordFailure: (runId, message) =>
      set((state) => ({ failures: { ...state.failures, [runId]: message } })),
    clearFailure: (runId) =>
      set((state) => {
        if (!(runId in state.failures)) return state;
        const { [runId]: _cleared, ...rest } = state.failures;
        return { failures: rest };
      }),
  }),
);

/** Whether the run's last End was refused and is still waiting for Retry. */
export function useEndChatFailed(runId: string): boolean {
  return useEndChatFailures((state) => runId in state.failures);
}
