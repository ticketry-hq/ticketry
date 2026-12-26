import { AUTO_START, DEMO_STATES } from "../../../demo/demoTickets";
import type { AgentChoice, MoveBy, StateRules } from "../../data/workflow/workflowData";

/** Where a ticket goes from each state on the demo Mac, and who may send it there. */
const MOVES: Readonly<Record<string, Readonly<Record<string, MoveBy>>>> = {
  ideas: { spec: "agents", implement: "people", cancelled: "people" },
  spec: { tickets: "agents", implement: "people", cancelled: "people" },
  tickets: { implement: "agents", cancelled: "people" },
  implement: { review: "agents", spec: "people", cancelled: "people" },
  review: { implement: "agents", done: "people", cancelled: "people" },
  done: { implement: "people" },
  cancelled: { ideas: "people" },
};

const PROMPTS: Readonly<Record<string, string>> = {
  ideas: "Read the ticket and talk it over until it is clear what to build.",
  spec: "Write down what is needed and why. Ask before you guess.",
  implement: "Build what the ticket says, with tests. Move it to Review when they pass.",
  review: "Read the change against the ticket. Report what is missing, then stop.",
};

export const DEMO_AGENTS: readonly AgentChoice[] = [
  {
    agent: "claude",
    name: "Claude",
    models: [
      { model: "claude-opus-5-6", name: "Opus 5.6", efforts: ["low", "medium", "high"] },
      { model: "claude-sonnet-5", name: "Sonnet 5", efforts: ["low", "medium", "high"] },
      { model: "claude-haiku-5", name: "Haiku 5", efforts: [] },
    ],
    profiles: [],
  },
  {
    agent: "codex",
    name: "Codex",
    models: [{ model: "gpt-6-codex", name: "GPT-6 Codex", efforts: ["medium", "high", "xhigh"] }],
    profiles: ["careful"],
  },
];

const inherited = { agent: null, model: null, effort: null, profile: null };

/** One type's rules in every state, by state id. */
export function demoTypeRules(typeId: string, typeName: string): Record<string, StateRules> {
  return Object.fromEntries(DEMO_STATES.map(({ id }) => [id, {
    typeId,
    typeName,
    revision: 4,
    autoStart: AUTO_START.has(id),
    agent: id === "implement"
      ? { agent: "claude", model: "claude-opus-5-6", effort: "high", profile: null }
      : inherited,
    prompt: PROMPTS[id] ?? "",
    skills: id === "implement" ? ["tdd"] : id === "review" ? ["code-review"] : [],
    moves: DEMO_STATES.filter((state) => state.id !== id).map((state) => ({
      stateId: state.id,
      stateName: state.name,
      by: MOVES[id]?.[state.id] ?? "nobody",
    })),
  }]));
}
