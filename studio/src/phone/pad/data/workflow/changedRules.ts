import type { RuleAgent, RulesChange, StateRules } from "./workflowData";

export const RULES_CHANGED =
  "These rules were changed meanwhile. The new ones are loaded, and what you entered is kept. Check them, then save again.";

/** The rules as they would be with the person's changes. */
export function changedRules(rules: StateRules, change: RulesChange): StateRules {
  const { moves, ...rest } = change;
  return {
    ...rules,
    ...rest,
    moves: moves
      ? rules.moves.map((move) => ({ ...move, by: moves[move.stateId] ?? move.by }))
      : rules.moves,
  };
}

const sameAgent = (a: RuleAgent, b: RuleAgent) =>
  a.agent === b.agent && a.model === b.model && a.effort === b.effort && a.profile === b.profile;

/** Whether what starts here would change, and which moves would. */
export function differences(rules: StateRules, wanted: StateRules) {
  const prompt = wanted.prompt.trim() !== rules.prompt.trim();
  const skills = wanted.skills.join("\n") !== rules.skills.join("\n");
  return {
    prompt,
    skills,
    start: prompt || skills || wanted.autoStart !== rules.autoStart || !sameAgent(wanted.agent, rules.agent),
    moves: wanted.moves.filter((move, index) => move.by !== rules.moves[index]!.by),
  };
}

export function hasDifferences(rules: StateRules, wanted: StateRules): boolean {
  const { start, moves } = differences(rules, wanted);
  return start || moves.length > 0;
}

/** Why the Mac could not take these rules, in plain words, or null. */
export function rulesProblem(
  rules: StateRules,
  wanted: StateRules,
  defaultAgent: string | null,
): string | null {
  if (!differences(rules, wanted).start) return null;
  if (!wanted.prompt.trim()) return "Write a prompt first. It tells the agent what to do here.";
  const { agent, profile, model } = wanted.agent;
  if (wanted.autoStart && !agent && !profile && !model && !defaultAgent) {
    return "Pick an agent first. Your Mac has no default one.";
  }
  return null;
}
