import type { StartOptions } from "../../../data/phoneData";
import { agentName } from "../../../parts/agentName";
import type { StartModel } from "../../data/ticket/ticketData";

export interface AgentPick {
  /** Null is what the ticket or its state is set to. */
  readonly agent: "claude" | "codex" | null;
  /** Empty is the agent's usual one. */
  readonly model: string;
  readonly effort: string;
}

export const USUAL_AGENT: AgentPick = { agent: null, model: "", effort: "" };

/** The agent a start uses, and the model picked for it when the Mac still has that one. */
export function resolvedAgent(options: StartOptions, models: readonly StartModel[], pick: AgentPick) {
  const picked = pick.agent && options.agents.includes(pick.agent) ? pick.agent : null;
  const usesSaved = !picked && options.savedModel !== null;
  const agent = picked ?? options.suggestedAgent;
  const model = usesSaved
    ? undefined
    : models.find((one) => one.provider === agent && one.model === pick.model);
  const effort = model?.efforts.find(({ id }) => id === pick.effort);
  return { agent, usesSaved, model, effort };
}

/** Which agent, and as which model with how much effort. */
export function StartAgentChoice({
  options,
  models,
  pick,
  onPick,
}: {
  options: StartOptions;
  models: readonly StartModel[];
  pick: AgentPick;
  onPick: (pick: AgentPick) => void;
}) {
  const { agent, usesSaved, model, effort } = resolvedAgent(options, models, pick);
  const own = models.filter(({ provider }) => provider === agent);
  return (
    <div className="start-agent" role="group" aria-label="Agent">
      <div className="two agents">
        {options.savedModel && (
          <button
            type="button"
            className="opt saved"
            aria-pressed={usesSaved}
            onClick={() => onPick(USUAL_AGENT)}
          >
            {options.savedModel}
            <small className="mut">Saved for this ticket</small>
          </button>
        )}
        {options.agents.map((name) => (
          <button
            key={name}
            type="button"
            className="opt"
            aria-pressed={!usesSaved && agent === name}
            onClick={() => onPick({ ...USUAL_AGENT, agent: name })}
          >
            {agentName(name)}
          </button>
        ))}
      </div>
      {!usesSaved && own.length > 0 && (
        <div className="picks">
          <label className="pick">
            <span>Model</span>
            <select
              value={model?.model ?? ""}
              onChange={(event) => onPick({ agent, model: event.target.value, effort: "" })}
            >
              <option value="">The usual one</option>
              {own.map((one) => <option key={one.model} value={one.model}>{one.name}</option>)}
            </select>
          </label>
          {model && model.efforts.length > 0 && (
            <label className="pick">
              <span>Effort</span>
              <select
                value={effort?.id ?? ""}
                onChange={(event) => onPick({ agent, model: model.model, effort: event.target.value })}
              >
                <option value="">The usual one</option>
                {model.efforts.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
              </select>
            </label>
          )}
        </div>
      )}
    </div>
  );
}
