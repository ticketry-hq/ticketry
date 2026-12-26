import { buildMergeConflictPrompt } from "../../../features/agents/worktrees/changes/mergeConflictPrompt";
import { usePhoneData } from "../../data/phoneData";
import { useRemembered } from "../../navigation/screenMemory";
import { usePhoneShell } from "../../parts/phoneShellContext";
import type { ConversationRequest } from "../../parts/unsentText";
import type { MergeConflict } from "../data/changes/changesData";

/** Older ones belong to merges that were settled long ago. */
const REQUESTS_KEPT = 10;

/**
 * Asks an agent in the module, not on the ticket: the conflict is in the
 * folder the merge goes to, and the ticket's agents work in another one.
 *
 * The request is kept with the unsent text until the Mac has settled it, so
 * that trying again, also after leaving or a restart, never puts a second
 * agent on the same files.
 */
export function useConflictHelper(moduleId: string, ticketId: string, conflict: MergeConflict) {
  const { actions, conversationOptions } = usePhoneData();
  const { open, say, sayProblem, standing, unsent } = usePhoneShell();
  const key = `conflict:${conflict.mergeId}`;
  const [busy, setBusy] = useRemembered(`${key}:busy`, false);
  const [problem, setProblem] = useRemembered<string | null>(`${key}:problem`, null);

  const newRequest = (): ConversationRequest => ({
    id: crypto.randomUUID(),
    asks: buildMergeConflictPrompt({
      taskId: ticketId,
      sourceBranch: conflict.source,
      destinationBranch: conflict.destination,
      destinationCheckout: conflict.folder,
      unmergedPaths: conflict.files,
    }),
  });
  const keep = (request: ConversationRequest | null) => unsent.update(({ requests }) => {
    const { [key]: _, ...others } = requests;
    return {
      requests: request
        ? Object.fromEntries([...Object.entries(others).slice(1 - REQUESTS_KEPT), [key, request]])
        : others,
    };
  });

  const ask = async () => {
    const request = unsent.read().requests[key] ?? newRequest();
    const isStillHere = standing();
    keep(request);
    setBusy(true);
    setProblem(null);
    const result = await actions.startConversation({ requestId: request.id, text: request.asks, moduleId, agent: null });
    setBusy(false);
    if (result.ok || result.spent) keep(null);
    if (!result.ok) {
      setProblem(result.message);
      if (!isStillHere()) sayProblem(`The agent for the conflict did not start. ${result.message}`);
      return;
    }
    const goThere = () => open({ screen: "conversation", runId: result.value.runId });
    if (isStillHere()) goThere();
    else say("An agent works on the conflict", { label: "Open", run: goThere });
  };
  return { busy, problem, blocked: conversationOptions(moduleId).blocked, ask: () => void ask() };
}
