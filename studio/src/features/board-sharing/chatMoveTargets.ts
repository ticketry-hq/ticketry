import { useCallback, useEffect } from "react";
import type { ChatMoveRuntime, ChatMoveTarget } from "../../runtime/moveChat";
import { createApolloStore } from "../../shared/apollo/localState";

type ChatMoveTargets = Record<string, readonly ChatMoveTarget[]>;
const noTargets: readonly ChatMoveTarget[] = [];
const useTargets = createApolloStore<ChatMoveTargets>("board-chat-move-targets", () => ({}));

export function useChatMoveTargets(runId: string, runtime: ChatMoveRuntime, enabled = true) {
  const select = useCallback((state: ChatMoveTargets) => state[runId] ?? noTargets, [runId]);
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    const stop = runtime.subscribe(runId, (targets) => {
      if (active) useTargets.setState({ [runId]: targets });
    });
    return () => {
      active = false;
      stop();
      useTargets.setState(({ [runId]: _, ...remaining }) => remaining, true);
    };
  }, [runId, runtime, enabled]);
  return useTargets(select);
}
