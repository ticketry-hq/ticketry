import type { LoadModuleLinksQuery } from "../../../features/module-links/generated/moduleLinks.documents";
import type { WorkTrackerProjectOpenQuery } from "../../../features/projects/generated/projects.documents";
import { visibleModules } from "../../../features/projects/modulePresentation";
import { modulesFromProjectOpen } from "../../../features/projects/queries/readTransport";
import { NO_LAUNCH_CHOICES, type LaunchChoices } from "../../../features/settings/launch-choices/launchChoices";
import { issueType, normalizedCatalog } from "../../../features/workflows/queries/projectCatalog";
import { assembleScopedWorkflowSettings } from "../../../features/workflows/queries/scopedWorkflowSettings";
import { publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import type { IssueType, ScopedWorkflowSettings, State } from "../../../shared/api/types";
import { compareStateOrder, stateColor } from "../../../shared/utilities/display";
import type { PhoneModule, PhoneState } from "../phoneData";

/** The agents this phone can start. */
export const PHONE_AGENTS = ["claude", "codex"] as const;
export type PhoneAgent = (typeof PHONE_AGENTS)[number];

/** Everything about the project that is not a ticket or a run. */
export interface PhoneCatalog {
  readonly projectId: string;
  readonly projectName: string;
  /** `CDN`, the first half of every ticket's key. */
  readonly projectKey: string;
  readonly states: readonly State[];
  readonly phoneStates: readonly PhoneState[];
  /** Visible, in the person's own order. */
  readonly modules: readonly PhoneModule[];
  /** Hidden modules included: Now and Search still name them. */
  readonly moduleById: ReadonlyMap<string, PhoneModule>;
  readonly types: readonly IssueType[];
  readonly workflowByType: ReadonlyMap<string, ScopedWorkflowSettings>;
  /** Turned on in Settings. */
  readonly agents: readonly PhoneAgent[];
  /** The agent of a stage that names none. */
  readonly defaultAgent: string | null;
  /** The models the person saved on tickets and states, on the Mac. */
  readonly launchChoices: LaunchChoices;
}

export function phoneState(state: State): PhoneState {
  return {
    id: state.id ?? "",
    name: state.name,
    group: state.group,
    color: stateColor(state),
  };
}

export function phoneCatalog(
  open: WorkTrackerProjectOpenQuery,
  links: LoadModuleLinksQuery,
  launchChoices: LaunchChoices = NO_LAUNCH_CHOICES,
): PhoneCatalog | null {
  const project = open.project.nodes[0];
  if (!project) return null;
  const catalog = normalizedCatalog(open);
  const states = [...catalog.states].sort(compareStateOrder);
  const types = catalog.issueTypes.map(issueType);
  const transitions = catalog.issueTypes.map((row) =>
    row.transitions.nodes.map((edge) => ({
      ...edge,
      from_state: publicWorktrackerId(edge.from_state),
      to_state: publicWorktrackerId(edge.to_state),
    })));

  const linked = new Set(
    links.moduleLinks.nodes
      .filter((link) => link.path.trim())
      .map((link) => publicWorktrackerId(link.moduleId)),
  );
  const modules = modulesFromProjectOpen(open);
  const moduleById = new Map(modules.map((module): [string, PhoneModule] => [
    module.id,
    { id: module.id, name: module.name, folderLinked: linked.has(module.id) },
  ]));
  const presentations = open.module_presentations.nodes.map((row) => ({
    ...row,
    module_id: publicWorktrackerId(row.module_id),
  }));

  const activated = new Set(
    catalog.providers.filter(({ activated }) => activated).map(({ slug }) => slug),
  );
  return {
    projectId: publicWorktrackerId(project.id),
    projectName: project.name,
    projectKey: project.slug,
    states,
    phoneStates: states.map(phoneState),
    modules: visibleModules(modules, presentations).flatMap(({ id }) => moduleById.get(id) ?? []),
    moduleById,
    types,
    workflowByType: new Map(types.map((type, index) => [
      type.id,
      assembleScopedWorkflowSettings(
        type,
        states,
        transitions[index]!,
        catalog.launchBindings,
        catalog.providers,
        catalog.agentModels,
        catalog.reasoningLevels,
        Boolean(catalog.globalDefault?.provider),
      ),
    ])),
    agents: PHONE_AGENTS.filter((agent) => activated.has(agent)),
    defaultAgent: catalog.globalDefault?.provider ?? null,
    launchChoices,
  };
}
