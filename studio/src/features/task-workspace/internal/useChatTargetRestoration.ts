import { useEffect, type MutableRefObject } from "react";
import {
  isScratchBucket,
  useInstantRunTicketsRead,
  type ForegroundOwner,
} from "../../agents/terminal";
import { CHAT_RUN_HOST } from "../../agents/status";
import { useClientStore } from "../../workspace-state";
import {
  rememberStudioWorkspaceTarget,
  type StudioWorkspaceTarget,
} from "../../workspace-state/studioWorkspaceTarget";

type RestoreRequest = {
  bucket: string;
  generation: number;
  target: StudioWorkspaceTarget;
};

/**
 * Settles a remembered hosted-chat target that was not listed when the
 * workspace was entered. Details stays shown until the workspace's durable
 * chat read answers. Listed as a hosted chat: its chat tab. Otherwise the target
 * becomes the run's terminal, which lands on that run's own session once it
 * is projected, or on Details (saved as Details) when the run has none, as a
 * missing terminal target does.
 */
export function useChatTargetRestoration({
  bucket,
  projectId,
  moduleId,
  owner,
  runsResolved,
  ticketChatIds,
  ticketChatsResolved = true,
  restorationEntry,
  restoreRequestRef,
  restoreGenerationRef,
  isCurrentRestoration,
  restoreTerminalTarget,
}: {
  bucket: string | null;
  projectId: string | null;
  moduleId: string | null;
  owner: ForegroundOwner;
  runsResolved: boolean;
  ticketChatIds?: ReadonlySet<string>;
  ticketChatsResolved?: boolean;
  restorationEntry: object;
  restoreRequestRef: MutableRefObject<RestoreRequest | null>;
  restoreGenerationRef: MutableRefObject<number>;
  isCurrentRestoration: (bucket: string, generation: number) => boolean;
  restoreTerminalTarget: (bucket: string, generation: number, fallbackWhenMissing: boolean) => void;
}): void {
  const scratch = isScratchBucket(bucket);
  const { tickets, resolved } = useInstantRunTicketsRead(
    scratch ? projectId : null,
    scratch ? moduleId : null,
  );
  useEffect(() => {
    const request = restoreRequestRef.current;
    if (
      owner !== "studio" ||
      !bucket ||
      request?.bucket !== bucket ||
      request.generation !== restoreGenerationRef.current ||
      request.target.kind !== "chat" ||
      !isCurrentRestoration(bucket, request.generation)
    ) {
      return;
    }
    const runId = request.target.agentRunId;
    const hosted = scratch
      ? tickets.some((ticket) => ticket.agentRunId === runId && ticket.host === CHAT_RUN_HOST && !ticket.closedAt)
      : ticketChatIds?.has(runId);
    if (hosted) {
      restoreRequestRef.current = null;
      useClientStore.getState().selectChatRun(bucket, runId, {
        preserveOutsideActivity: request.target.preserveOutsideActivity,
      });
      return;
    }
    if (scratch ? !resolved : !ticketChatsResolved || !runsResolved) return;
    const terminal: StudioWorkspaceTarget = { kind: "terminal", agentRunId: runId };
    rememberStudioWorkspaceTarget(bucket, terminal);
    restoreRequestRef.current = { ...request, target: terminal };
    restoreTerminalTarget(bucket, request.generation, runsResolved);
  }, [
    bucket,
    owner,
    resolved,
    restorationEntry,
    restoreGenerationRef,
    restoreRequestRef,
    restoreTerminalTarget,
    runsResolved,
    scratch,
    tickets,
    ticketChatIds,
    ticketChatsResolved,
    isCurrentRestoration,
  ]);
}
