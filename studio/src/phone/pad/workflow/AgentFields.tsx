import type { RuleAgent, RulesOfState } from "../data/workflow/workflowData";

const DEFAULT: RuleAgent = { agent: null, model: null, effort: null, profile: null };

const EFFORT_WORDS: Readonly<Record<string, string>> = { xhigh: "Extra high" };
const effortWord = (effort: string) =>
  EFFORT_WORDS[effort] ?? effort.charAt(0).toUpperCase() + effort.slice(1);

/** One choice names the agent and its model: the Mac records an agent only through one of its models. */
const choiceKey = ({ agent, model, profile }: RuleAgent) =>
  model || profile ? [agent, model ? "model" : "profile", model ?? profile].join("/") : "";

/** What starts here, and how hard it thinks. */
export function AgentFields({
  agent,
  choices: { agents, defaultAgent },
  onChange,
}: {
  agent: RuleAgent;
  choices: Omit<RulesOfState, "types">;
  onChange: (agent: RuleAgent) => void;
}) {
  const groups = agents.map(({ agent: slug, name, models, profiles }) => ({
    name,
    options: [
      ...models.map(({ model, name: modelName, efforts }) => ({
        words: modelName,
        efforts,
        value: { ...DEFAULT, agent: slug, model },
      })),
      ...profiles.map((profile) => ({
        words: `Profile “${profile}”`,
        efforts: [] as readonly string[],
        value: { ...DEFAULT, agent: slug, profile },
      })),
    ],
  }));
  const options = groups.flatMap((group) => group.options);
  const current = choiceKey(agent);
  const chosen = options.find(({ value }) => choiceKey(value) === current);
  const efforts = chosen?.efforts ?? [];
  return (
    <div className={efforts.length ? "agent-fields two" : "agent-fields"}>
      <label className="field">
        <span>Agent and model</span>
        <select
          value={current}
          onChange={(event) => {
            const next = options.find(({ value }) => choiceKey(value) === event.target.value);
            const keepsEffort = !!agent.effort && !!next?.efforts.includes(agent.effort);
            onChange(next ? { ...next.value, effort: keepsEffort ? agent.effort : null } : DEFAULT);
          }}
        >
          <option value="">Your Mac’s default{defaultAgent ? ` (${defaultAgent})` : ""}</option>
          {current && !chosen && (
            <option value={current}>{agent.model ?? agent.profile} (not available now)</option>
          )}
          {groups.map(({ name, options: inGroup }) => inGroup.length > 0 && (
            <optgroup key={name} label={name}>
              {inGroup.map(({ words, value }) => (
                <option key={choiceKey(value)} value={choiceKey(value)}>{words}</option>
              ))}
            </optgroup>
          ))}
        </select>
      </label>
      {efforts.length > 0 && (
        <label className="field">
          <span>Effort</span>
          <select
            value={agent.effort ?? ""}
            onChange={(event) => onChange({ ...agent, effort: event.target.value || null })}
          >
            <option value="">Its usual one</option>
            {efforts.map((effort) => <option key={effort} value={effort}>{effortWord(effort)}</option>)}
          </select>
        </label>
      )}
    </div>
  );
}
