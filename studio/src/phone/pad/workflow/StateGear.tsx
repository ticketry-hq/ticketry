import type { PhoneState } from "../../data/phoneData";
import { GearIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";

/** Beside a state's name in the left column: opens its rules. */
export function StateGear({ state, moduleId }: { state: PhoneState; moduleId: string }) {
  const { showSheet } = usePhoneShell();
  return (
    <button
      type="button"
      className="group-action gear"
      aria-haspopup="dialog"
      aria-label={`Rules for ${state.name}`}
      onClick={() => showSheet({
        kind: "panel",
        panel: { part: "workflow", name: "rules", stateId: state.id, moduleId },
      })}
    >
      <GearIcon />
    </button>
  );
}
