import { createApolloStore } from "../../shared/apollo/localState";

interface ClosingChatsState {
  /** Runs whose hosted chat close has been sent and not yet answered. */
  closing: Readonly<Record<string, true>>;
  markClosing: (runId: string) => void;
  clearClosing: (runId: string) => void;
}

/**
 * Which hosted chats are being closed. The tab shows its Closing state from
 * here, and a second close of the same run is ignored while it is set, so
 * the button, Command-W, `q` and the chat-view chord send one request.
 */
export const useClosingChats = createApolloStore<ClosingChatsState>(
  "closing-chats",
  (set) => ({
    closing: {},
    markClosing: (runId) =>
      set((state) => ({ closing: { ...state.closing, [runId]: true } })),
    clearClosing: (runId) =>
      set((state) => {
        if (!(runId in state.closing)) return state;
        const { [runId]: _cleared, ...rest } = state.closing;
        return { closing: rest };
      }),
  }),
);

/** Whether the run's chat close is in flight, read once (outside React). */
export function isChatClosing(runId: string): boolean {
  return runId in useClosingChats.getState().closing;
}

/** Whether the run's chat close is in flight. */
export function useChatClosing(runId: string): boolean {
  return useClosingChats((state) => runId in state.closing);
}

/** The runs whose chat close is in flight, keyed by run id. */
export function useClosingChatRuns(): Readonly<Record<string, true>> {
  return useClosingChats((state) => state.closing);
}
