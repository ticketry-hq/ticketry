import { useState } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import { Sheet } from "../../sheets/Sheet";
import { usePadData } from "../data/padData";
import type { RulesOfState } from "../data/workflow/workflowData";
import { usePanelState } from "../usePanelState";
import { RulesForm } from "./RulesForm";

/** What happens in one state, for one ticket type at a time. */
export function StateRulesSheet({ stateId, moduleId }: { stateId: string; moduleId: string }) {
  const { board } = usePhoneShell();
  const loaded = usePadData().workflow.useStateRules(stateId);
  const name = board.stateById.get(stateId)?.name ?? "this state";
  return (
    <Sheet label={`Rules for ${name}`} className="rules">
      <h2 className="sheet-title">Rules for {name}</h2>
      {loaded.status === "loading" && <p className="p mut">Loading…</p>}
      {loaded.status === "failed" && <p className="p">{loaded.message}</p>}
      {loaded.status === "ready" && (
        <RulesByType rules={loaded.value} stateId={stateId} stateName={name} moduleId={moduleId} />
      )}
    </Sheet>
  );
}

function RulesByType({
  rules: { types, ...choices },
  stateId,
  stateName,
  moduleId,
}: {
  rules: RulesOfState;
  stateId: string;
  stateName: string;
  moduleId: string;
}) {
  const [chosen, setChosen] = usePanelState<string | null>("rules-type", null);
  const [busy, setBusy] = useState(false);
  const rules = types.find(({ typeId }) => typeId === chosen) ?? types[0];
  if (!rules) return <p className="p">No ticket type uses this state. Add it to one on your Mac.</p>;
  return (
    <>
      {types.length > 1 && (
        <div className="modules" role="group" aria-label="Ticket type">
          {types.map(({ typeId, typeName }) => (
            <button
              key={typeId}
              type="button"
              className="opt"
              aria-pressed={typeId === rules.typeId}
              disabled={busy}
              onClick={() => setChosen(typeId)}
            >
              {typeName}
            </button>
          ))}
        </div>
      )}
      <RulesForm
        key={rules.typeId}
        rules={rules}
        choices={choices}
        stateId={stateId}
        stateName={stateName}
        moduleId={moduleId}
        onBusy={setBusy}
      />
    </>
  );
}
