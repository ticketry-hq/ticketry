import { useId } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { useSheetAction } from "../../sheets/useSheetAction";
import { changedRules, hasDifferences } from "../data/workflow/changedRules";
import { usePadData } from "../data/padData";
import type { MoveBy, RulesChange, RulesOfState, StateRules } from "../data/workflow/workflowData";
import { AgentFields } from "./AgentFields";
import { SkillsField } from "./SkillsField";
import { useRulesDraft } from "./useRulesDraft";

const MOVE_WORDS: Readonly<Record<MoveBy, string>> = {
  nobody: "Not allowed",
  people: "Only a person",
  agents: "A person or an agent",
};

export function RulesForm({
  rules,
  choices,
  stateId,
  stateName,
  moduleId,
  onBusy,
}: {
  rules: StateRules;
  choices: Omit<RulesOfState, "types">;
  stateId: string;
  stateName: string;
  moduleId: string;
  onBusy: (busy: boolean) => void;
}) {
  const { workflow } = usePadData();
  const { locked, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const { draft, setDraft, settle, renew } = useRulesDraft(rules.typeId, stateId);
  const id = useId();

  const change = draft?.change ?? {};
  const wanted = changedRules(rules, change);
  const isChanged = hasDifferences(rules, wanted);
  const edit = (next: RulesChange) =>
    setDraft({ change: { ...change, ...next }, revision: draft?.revision ?? rules.revision });

  const save = async () => {
    if (!isChanged) return;
    onBusy(true);
    const answer = workflow
      .saveStateRules({
        typeId: rules.typeId, stateId, moduleId, change, revision: draft?.revision ?? rules.revision,
      })
      .then((result) => {
        if (result.ok) return { ok: true, value: result.revision } as const;
        if (result.newRevision) renew(change, result.newRevision);
        return result;
      });
    await run(`Rules for ${stateName}`, answer, (revision, stillOpen) => {
      settle(change, revision);
      if (stillOpen) closeSheet();
      say(`Rules saved for every ${rules.typeName} in ${stateName}`);
    });
    onBusy(false);
  };

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <fieldset disabled={busy}>
        <button
          type="button"
          role="switch"
          className="row"
          aria-checked={wanted.autoStart}
          onClick={() => edit({ autoStart: !wanted.autoStart })}
        >
          <span className="grow">Start an agent when a {rules.typeName} arrives here</span>
          <span className="switch" aria-hidden="true" />
        </button>
        <AgentFields agent={wanted.agent} choices={choices} onChange={(agent) => edit({ agent })} />
        <label className="field">
          <span>Prompt</span>
          <textarea
            rows={6}
            placeholder="What should the agent do here?"
            value={wanted.prompt}
            onChange={(event) => edit({ prompt: event.target.value })}
          />
        </label>
        <SkillsField
          skills={wanted.skills}
          onChange={(skills) => edit({ skills })}
        />
        <section aria-labelledby={`${id}-moves`}>
          <h3 className="h" id={`${id}-moves`}>From {stateName} it may go to</h3>
          {wanted.moves.map((move) => (
            <label className="move-rule" key={move.stateId}>
              <span className="grow">{move.stateName}</span>
              <select
                value={move.by}
                onChange={(event) =>
                  edit({ moves: { ...change.moves, [move.stateId]: event.target.value as MoveBy } })}
              >
                {Object.entries(MOVE_WORDS).map(([by, words]) => (
                  <option key={by} value={by}>{words}</option>
                ))}
              </select>
            </label>
          ))}
        </section>
      </fieldset>
      <footer className="rules-end">
        <p className="warn">
          This counts for every {rules.typeName} in {stateName}, in all modules, not for one ticket.
        </p>
        {problem && <p className="problem" role="alert">{problem}</p>}
        <div className="two">
          <button type="submit" className="btn" disabled={busy || locked || !isChanged}>
            {busy ? "Saving…" : "Save rules"}
          </button>
          <button
            type="button"
            className="btn sec"
            disabled={busy}
            onClick={() => (isChanged ? setDraft(null) : closeSheet())}
          >
            {isChanged ? "Undo changes" : "Close"}
          </button>
        </div>
      </footer>
    </form>
  );
}
