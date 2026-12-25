import type { WorkTrackerProjectOpenQuery } from "../../../../features/projects/generated/projects.documents";
import { providerDisplayName, modelDisplayName } from "../../../../features/agent-start/modelNames";
import { normalizedCatalog } from "../../../../features/workflows/queries/projectCatalog";
import { workflowMemberStateIds } from "../../../../features/workflows/workflowMembership";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { phoneCatalog, type PhoneCatalog } from "../../../data/board/phoneCatalog";
import type { AgentChoice, RulesOfState, StateRules } from "./workflowData";

/** The project's workflows as the cache holds them, or null when it has no project. */
export const workflowsOf = (open: WorkTrackerProjectOpenQuery): PhoneCatalog | null =>
  phoneCatalog(open, { moduleLinks: { nodes: [] } });

export function rulesOfState(open: WorkTrackerProjectOpenQuery, stateId: string): RulesOfState | null {
  const catalog = workflowsOf(open);
  if (!catalog) return null;
  return {
    types: catalog.types.flatMap((type) => {
      const rules = type.level === "task" ? stateRules(catalog, type, stateId) : null;
      return rules ? [rules] : [];
    }),
    agents: agentChoices(open),
    defaultAgent: catalog.defaultAgent && providerDisplayName(catalog.defaultAgent),
  };
}

/** Null when tickets of this type never come to this state. */
function stateRules(
  catalog: PhoneCatalog,
  type: PhoneCatalog["types"][number],
  stateId: string,
): StateRules | null {
  const workflow = catalog.workflowByType.get(type.id);
  if (!workflow) return null;
  const members = workflowMemberStateIds(workflow);
  if (!members.has(stateId)) return null;
  const binding = workflow.launch_bindings.find((one) => one.state_id === stateId);
  const moves = new Map(workflow.transitions.flatMap((edge) =>
    edge.from_state_id === stateId ? [[edge.to_state_id, edge.agent_allowed] as const] : []));
  return {
    typeId: type.id,
    typeName: type.name,
    revision: workflow.workflow_revision,
    autoStart: binding?.auto_start ?? false,
    agent: {
      agent: binding?.agent ?? null,
      model: binding?.model ?? null,
      effort: binding?.reasoning ?? null,
      profile: binding?.profile ?? null,
    },
    prompt: binding?.prompt ?? "",
    skills: binding?.stage_skills ?? [],
    moves: catalog.phoneStates
      .filter(({ id }) => id !== stateId && members.has(id))
      .map(({ id, name }) => ({
        stateId: id,
        stateName: name,
        by: moves.has(id) ? (moves.get(id) ? "agents" : "people") : "nobody",
      })),
  };
}

function agentChoices(open: WorkTrackerProjectOpenQuery): AgentChoice[] {
  const { configurableProviders, agentModels, reasoningLevels } = normalizedCatalog(open);
  const effortById = new Map(reasoningLevels.map(({ id, name }) => [compactWorktrackerId(id), name]));
  return configurableProviders.filter(({ activated }) => activated).map(({ id, slug }) => ({
    agent: slug,
    name: providerDisplayName(slug),
    models: agentModels
      .filter(({ provider }) => provider === slug || compactWorktrackerId(provider) === compactWorktrackerId(id))
      .map((model) => ({
        model: model.name,
        name: modelDisplayName(model.name),
        efforts: model.reasoning_levels.nodes.flatMap(({ reasoning_level_id }) =>
          effortById.get(compactWorktrackerId(reasoning_level_id)) ?? []),
      })),
    profiles: slug === "codex" ? open.provider_catalog.codex_profiles : [],
  }));
}
