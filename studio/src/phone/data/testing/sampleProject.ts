/** An invented project, in the shape the Mac answers with. */
import type { LoadModuleLinksQuery } from "../../../features/module-links/generated/moduleLinks.documents";
import type { WorkTrackerProjectOpenQuery } from "../../../features/projects/generated/projects.documents";
import { publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import type { PhoneTicketFieldsFragment } from "../generated/phoneTickets.documents";

const AT = "2026-08-22T10:00:00Z";

/** A stable compact id per name: `rawId("state", 2)`. */
const KINDS = ["project", "state", "type", "module", "ticket", "provider", "model"] as const;
export function rawId(kind: (typeof KINDS)[number], number: number): string {
  return `${KINDS.indexOf(kind) + 1}`.padStart(8, "a") + `${number}`.padStart(24, "0");
}

/** The same id as screens see it. */
export const sampleId = (kind: (typeof KINDS)[number], number: number) =>
  publicWorktrackerId(rawId(kind, number));

export const IDEAS = 1, READY = 2, IMPLEMENT = 3, REVIEW = 4, DONE = 5, CANCELLED = 6;
export const STORY = 1, BUG = 2;
/** `Phone` has a folder, `Site` has none, `Attic` has one and is hidden. */
export const PHONE = 1, SITE = 2, ATTIC = 3;

const STATES: readonly [number, string, string][] = [
  [IDEAS, "Ideas", "backlog"],
  [READY, "Ready", "unstarted"],
  [IMPLEMENT, "Implement", "started"],
  [REVIEW, "Review", "started"],
  [DONE, "Done", "completed"],
  [CANCELLED, "Cancelled", "cancelled"],
];
const MOVES: readonly [number, number][] = [
  [IDEAS, READY], [IDEAS, IMPLEMENT], [READY, IMPLEMENT], [IMPLEMENT, REVIEW],
  [REVIEW, IMPLEMENT], [REVIEW, DONE], [IDEAS, CANCELLED], [READY, CANCELLED],
];

type Open = WorkTrackerProjectOpenQuery;
type TypeRow = Open["issue_types"]["nodes"][number];
type Binding = TypeRow["launch_bindings"]["nodes"][number];

/** Adds the type names the cache files rows under. */
const row = <T extends object>(__typename: string, fields: T): T => ({ __typename, ...fields });
const list = <T>(nodes: T[]) => ({ __typename: "Connection", nodes });

export function binding(
  type: number,
  state: number,
  change: Partial<Pick<Binding, "prompt" | "auto_start" | "subtree_run_enabled" | "model">> = {},
): Binding {
  return row("LaunchBinding", {
    id: type * 100 + state,
    issue_type: rawId("type", type),
    state: rawId("state", state),
    prompt: "Work on it.",
    required_skills: [],
    stage_skills: [],
    pipeline: null,
    profile: null,
    model: null,
    reasoning: null,
    auto_start: false,
    subtree_run_enabled: false,
    created_at: AT,
    updated_at: AT,
    state_record: row("WorktrackerState", { id: rawId("state", state), sort_order: state }),
    ...change,
  });
}

function issueType(
  number: number,
  name: string,
  bindings: Binding[],
  handoff: SampleProjectChange["handoff"] = [],
): TypeRow {
  return row("WorktrackerIssuetype", {
    id: rawId("type", number),
    project: rawId("project", 1),
    name,
    level: "task",
    color: "#888888",
    sort_order: number,
    start_state: rawId("state", IDEAS),
    workflow_revision: 1,
    is_pathfind: false,
    created_at: AT,
    updated_at: AT,
    transitions: list(MOVES.map(([from, to], index) => row("Transition", {
      id: number * 100 + index,
      issue_type: rawId("type", number),
      from_state: rawId("state", from),
      to_state: rawId("state", to),
      agent_allowed: true,
      handoff: handoff.some(([a, b]) => a === from && b === to),
      fromState: row("WorktrackerState", { id: rawId("state", from), sort_order: from }),
      toState: row("WorktrackerState", { id: rawId("state", to), sort_order: to }),
    }))),
    launch_bindings: list(bindings),
  });
}

export interface SampleProjectChange {
  readonly storyBindings?: Binding[];
  /** Agents that are turned on. */
  readonly activated?: readonly string[];
  readonly defaultAgent?: string | null;
  /** Moves of a Story, from and to, that hand over to the agent on it. */
  readonly handoff?: readonly (readonly [number, number])[];
}

/**
 * Stories explore in Ideas with the default agent and start by themselves in
 * Implement with Codex, where sub-tickets can also run one at a time.
 */
export function sampleProjectOpen(change: SampleProjectChange = {}): Open {
  const activated = change.activated ?? ["claude", "codex"];
  const defaultAgent = change.defaultAgent === undefined ? "claude" : change.defaultAgent;
  const project = row("WorktrackerProject", { id: rawId("project", 1), slug: "SMP" });
  const providers = ["claude", "codex", "gemini"].map((slug, index) => row("ProviderChoice", {
    id: rawId("provider", index + 1),
    slug,
    activated: activated.includes(slug),
    supports_unattended: true,
  }));
  const module = (number: number, name: string) => row("WorktrackerIssue", {
    id: rawId("module", number),
    name,
    rank: `a${number}`,
    project_id: rawId("project", 1),
    sequence_id: `${number}`,
    is_archived: false,
    issue_type: rawId("type", 9),
    state_revision: 1,
    project,
  });
  const presentation = (number: number, rank: string, hidden = false) =>
    row("ModulePresentation", {
      rank,
      module_id: rawId("module", number),
      tab_hidden: hidden,
      module: row("WorktrackerIssue", {
        id: rawId("module", number),
        project_id: rawId("project", 1),
      }),
    });
  return {
    project: list([{ ...project, name: "Sample", description: "", created_at: AT }]),
    modules: list([module(PHONE, "Phone"), module(SITE, "Site"), module(ATTIC, "Attic")]),
    // The person dragged Site in front of Phone.
    module_presentations: list([
      presentation(PHONE, "b"), presentation(SITE, "a"), presentation(ATTIC, "c", true),
    ]),
    states: list(STATES.map(([number, name, group]) => row("WorktrackerState", {
      id: rawId("state", number),
      project: rawId("project", 1),
      name,
      group,
      color: "#7dcfff",
      sort_order: number,
      is_protected: false,
      created_at: AT,
      updated_at: AT,
    }))),
    issue_types: list([
      issueType(STORY, "Story", change.storyBindings ?? [
        binding(STORY, IDEAS),
        binding(STORY, IMPLEMENT, {
          auto_start: true, subtree_run_enabled: true, model: rawId("model", 1),
        }),
      ], change.handoff),
      issueType(BUG, "Bug", []),
    ]),
    provider_catalog: row("ProviderCatalog", {
      codex_profiles: [],
      configurable_providers: providers,
      providers,
      agent_models: [row("AgentModel", {
        id: rawId("model", 1),
        name: "sample-codex-model",
        provider: rawId("provider", 2),
        reasoning_levels: list([]),
      })],
      reasoning_levels: [],
      global_default: defaultAgent && row("GlobalDefault", {
        provider: defaultAgent, profile: null, model: null, reasoning: null,
      }),
    }),
  } as Open;
}

export function sampleLinks(...modules: number[]): LoadModuleLinksQuery {
  return {
    moduleLinks: list((modules.length ? modules : [PHONE, ATTIC]).map((number) =>
      row("ModuleLinks", {
        id: `link-${number}`,
        moduleId: rawId("module", number),
        path: `/work/module-${number}`,
      }))),
  };
}

export interface SampleTicket {
  readonly state?: number;
  readonly type?: number;
  readonly module?: number;
  readonly parent?: number;
  readonly blockedBy?: readonly number[];
  readonly rank?: string;
  readonly archived?: boolean;
  readonly name?: string;
}

/** Ticket `number` as the light list holds it; `SMP-<number>`. */
export function sampleTicket(number: number, change: SampleTicket = {}): PhoneTicketFieldsFragment {
  const module = rawId("module", change.module ?? PHONE);
  return row("WorktrackerIssue", {
    id: rawId("ticket", number),
    name: change.name ?? `Ticket ${number}`,
    sequence_id: `${number}`,
    state_id: rawId("state", change.state ?? IDEAS),
    issue_type_id: rawId("type", change.type ?? STORY),
    parent_id: change.parent ? rawId("ticket", change.parent) : module,
    module_id: module,
    rank: change.rank ?? `m${number}`,
    is_archived: change.archived ?? false,
    state_revision: 1,
    blocked_by_edges: list((change.blockedBy ?? []).map((blocker) => row("Blocker", {
      id: number * 1000 + blocker,
      to_issue_id: rawId("ticket", blocker),
    }))),
  });
}

/** The whole ticket, as the single-ticket query and every write answer with it. */
export function sampleWorkItem(ticket: PhoneTicketFieldsFragment, description = "") {
  return {
    ...ticket,
    description,
    project_id: rawId("project", 1),
    workspace_tab_order: null,
    sprint_id: null,
    created_at: AT,
    updated_at: AT,
    project: row("WorktrackerProject", { id: rawId("project", 1), slug: "SMP" }),
    state_record: null,
    issue_type_record: null,
    children: list([]),
    blocks_edges: list([]),
  };
}
