/**
 * The rules of one state for one ticket type: what an arrival starts, and
 * where a ticket may go from there. They count for every ticket of that type.
 */
import type { ActionFailure, Loaded } from "../../../data/phoneData";

/** Who may move a ticket along: nobody, a person, or an agent as well. */
export type MoveBy = "nobody" | "people" | "agents";

export interface RuleMove {
  readonly stateId: string;
  readonly stateName: string;
  readonly by: MoveBy;
}

/** What starts here. Every part null is the Mac's default. */
export interface RuleAgent {
  readonly agent: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  /** A Codex profile, which brings its own model. */
  readonly profile: string | null;
}

export interface StateRules {
  readonly typeId: string;
  readonly typeName: string;
  /** Raised by every change to this type's rules. A save names the one it started from. */
  readonly revision: number;
  readonly autoStart: boolean;
  readonly agent: RuleAgent;
  readonly prompt: string;
  readonly skills: readonly string[];
  /** One for every other state of this type, in workflow order. */
  readonly moves: readonly RuleMove[];
}

/** An agent that is turned on, with what it can run. */
export interface AgentChoice {
  readonly agent: string;
  readonly name: string;
  readonly models: readonly { readonly model: string; readonly name: string; readonly efforts: readonly string[] }[];
  readonly profiles: readonly string[];
}

export interface RulesOfState {
  /** The types that use this state, in the Mac's order. */
  readonly types: readonly StateRules[];
  readonly agents: readonly AgentChoice[];
  /** What starts when a state names no agent, or null when the Mac has no default. */
  readonly defaultAgent: string | null;
}

/** What the person changed. What is not named here stays as the Mac has it. */
export interface RulesChange {
  readonly autoStart?: boolean;
  readonly agent?: RuleAgent;
  readonly prompt?: string;
  readonly skills?: readonly string[];
  /** By the state a ticket goes to. */
  readonly moves?: Readonly<Record<string, MoveBy>>;
}

export type RulesSaved =
  /** The rules as saved have this revision. */
  | { readonly ok: true; readonly revision: number }
  | (ActionFailure & {
      /** The newest rules are loaded and the person was told: the next save starts from this one. */
      readonly newRevision?: number;
    });

export interface WorkflowData {
  /** A hook: follows the Mac while mounted. */
  useStateRules(stateId: string): Loaded<RulesOfState>;
  saveStateRules(input: {
    readonly typeId: string;
    readonly stateId: string;
    /** The one the person saw when the change began. */
    readonly revision: number;
    readonly change: RulesChange;
    /** Where the skills are looked up. */
    readonly moduleId: string;
  }): Promise<RulesSaved>;
}
