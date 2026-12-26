import {
  launchBindingUpsertMutation,
  resolveLaunchBindingCatalog,
} from "../../../../features/workflows/internal/launchBindingUpsert";
import { resolveStageSkillSave } from "../../../../features/workflows/internal/resolveStageSkillSave";
import {
  transitionCreationMutation,
  transitionDeletionMutation,
  transitionUpdateMutation,
} from "../../../../features/workflows/internal/workflowPolicyMutations";
import { readProjectOpen } from "../../../../features/projects/queries/readTransport";
import { checkStageSkillAvailability } from "../../../../features/workflows/skillAvailability/transport";
import { workflowMemberStateIds } from "../../../../features/workflows/workflowMembership";
import { ApiError } from "../../../../shared/api/errors";
import type { LaunchBindingInput, ScopedWorkflowSettings } from "../../../../shared/api/types";
import { executeDeclaredMutation, mutationFailurePhase } from "../../../../shared/apollo/declaredMutation";
import { failureMessage, isRefusal } from "../../../data/actions/refusalMessages";
import type { PhoneCatalog } from "../../../data/board/phoneCatalog";
import { changedRules, differences, hasDifferences, RULES_CHANGED, rulesProblem } from "./changedRules";
import type { RulesOfState, RulesSaved, StateRules, WorkflowData } from "./workflowData";

const PART_SAVED = "Part of this is saved.";

const SENTENCES: Readonly<Record<string, string>> = {
  provider_not_activated: "This agent is turned off on your Mac. Pick another one.",
  unattended_launch_unsupported: "This agent cannot start by itself. Pick another one.",
  agent_not_configured: "Pick an agent first. Your Mac has no default one.",
  unsupported_model: "Your Mac no longer has this model. Pick another one.",
  unsupported_reasoning: "This model does not have that effort. Pick another one.",
};

type SaveInput = Parameters<WorkflowData["saveStateRules"]>[0];

/** The Mac's workflows as last read. */
export interface KnownRules {
  readonly projectId: string;
  readonly catalog: PhoneCatalog;
  readonly state: RulesOfState;
}

const codeOf = (error: unknown): string =>
  error instanceof ApiError ? String((error.body as { code?: unknown } | null)?.code ?? "") : "";

/** Saves in as many steps as the Mac has operations for it, each on the revision the one before left. */
export async function saveStateRules(
  { typeId, stateId, revision, change, moduleId }: SaveInput,
  known: () => KnownRules | null,
): Promise<RulesSaved> {
  const start = known();
  const rules = start?.state.types.find((type) => type.typeId === typeId);
  const workflow = start?.catalog.workflowByType.get(typeId);
  if (!start || !rules || !workflow) {
    return { ok: false, message: "This ticket type no longer uses this state." };
  }
  if (rules.revision !== revision) {
    return { ok: false, message: RULES_CHANGED, newRevision: rules.revision };
  }

  const wanted = changedRules(rules, change);
  const problem = rulesProblem(rules, wanted, start.state.defaultAgent)
    ?? cutOff(start.catalog, workflow, stateId, wanted);
  if (problem) return { ok: false, message: problem };

  const { projectId } = start;
  const scope = { projectId, typeId };
  let next = revision;
  let saved = 0;
  /** A write that only could not be read back is done. */
  const step = async (write: (workflowRevision: number) => Promise<unknown>) => {
    try {
      await write(next);
      // A write that changed nothing leaves the revision as it was.
      const read = known()?.catalog.workflowByType.get(typeId)?.workflow_revision;
      next = read === next ? next : next + 1;
    } catch (error) {
      if (mutationFailurePhase(error) !== "refresh") throw error;
      next += 1;
    }
    saved += 1;
  };

  try {
    const { start: startChanges, moves } = differences(rules, wanted);
    if (startChanges) {
      const upsert = await launchUpsert(rules, wanted, workflow, { ...scope, stateId, moduleId });
      await step((workflowRevision) =>
        executeDeclaredMutation(launchBindingUpsertMutation, { ...upsert, workflowRevision }));
    }
    // What is taken away goes last, so nothing is cut off on the way.
    for (const move of [...moves].sort((a, b) => Number(a.by === "nobody") - Number(b.by === "nobody"))) {
      const edge = workflow.transitions.find((one) =>
        one.from_state_id === stateId && one.to_state_id === move.stateId);
      const target = { ...scope, fromStateId: stateId, toStateId: move.stateId };
      const policy = { ...target, agentAllowed: move.by === "agents", handoff: edge?.handoff ?? false };
      await step((workflowRevision) => {
        if (move.by === "nobody") {
          return executeDeclaredMutation(transitionDeletionMutation, { ...target, workflowRevision });
        }
        return edge
          ? executeDeclaredMutation(transitionUpdateMutation, { ...policy, workflowRevision })
          : executeDeclaredMutation(transitionCreationMutation, { ...policy, workflowRevision });
      });
    }
    return { ok: true, revision: next };
  } catch (error) {
    // Whatever happened, the person goes on from what the Mac has now.
    await readProjectOpen(projectId, "network-only").catch(() => {});
    const newest = known()?.state.types.find((type) => type.typeId === typeId);
    const partly = saved > 0 ? `${PART_SAVED} ` : "";
    if (!isRefusal(error)) {
      // The answer was lost, not always the write.
      if (newest && !hasDifferences(newest, wanted)) return { ok: true, revision: newest.revision };
      return { ok: false, message: partly + failureMessage(error) };
    }
    const code = codeOf(error);
    const said = code === "stale_revision" ? RULES_CHANGED : SENTENCES[code] ?? failureMessage(error);
    return { ok: false, message: partly + said, ...(newest && { newRevision: newest.revision }) };
  }
}

/**
 * The one write that holds everything about the agent. The Mac reads a part
 * that is left out as cleared, so what the person did not touch, or cannot see
 * here, goes along as it was.
 */
async function launchUpsert(
  rules: StateRules,
  wanted: StateRules,
  workflow: ScopedWorkflowSettings,
  scope: { projectId: string; typeId: string; stateId: string; moduleId: string },
) {
  const { moduleId, ...target } = scope;
  const { agent, model, effort, profile } = wanted.agent;
  const changed = differences(rules, wanted);
  const before = workflow.launch_bindings.find(({ state_id }) => state_id === scope.stateId);
  let binding: LaunchBindingInput = {
    agent, model, reasoning: effort, profile,
    prompt: wanted.prompt.trim(),
    stage_skills: [...wanted.skills],
    required_skills: before?.required_skills ?? [],
    pipeline: before?.pipeline ?? null,
  };
  if (changed.skills) {
    binding = await resolveStageSkillSave(binding, checkStageSkillAvailability, moduleId);
  }
  return resolveLaunchBindingCatalog({
    ...target,
    workflowRevision: rules.revision,
    binding,
    autoStart: wanted.autoStart,
    subtreeRunEnabled: before?.subtree_run_enabled ?? false,
  });
}

/** The Mac deletes the rules of a state nothing leads to any more, so such a change is made there. */
function cutOff(
  catalog: PhoneCatalog,
  workflow: ScopedWorkflowSettings,
  stateId: string,
  wanted: StateRules,
): string | null {
  const kept = workflow.transitions.filter(({ from_state_id }) => from_state_id !== stateId);
  const own = wanted.moves.filter(({ by }) => by !== "nobody").map((move) => ({
    from_state_id: stateId, to_state_id: move.stateId, agent_allowed: true, handoff: false,
  }));
  const reached = workflowMemberStateIds({ ...workflow, transitions: [...kept, ...own] });
  const lost = catalog.phoneStates.find(({ id }) =>
    workflowMemberStateIds(workflow).has(id) && !reached.has(id));
  return lost
    ? `Then no ${wanted.typeName} could reach ${lost.name}, and its rules would be deleted. Do that on your Mac.`
    : null;
}
