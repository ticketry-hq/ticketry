import {
  SETTINGS_CHECKBOX_CLASS,
  SettingsStatusLine,
} from "../../shared/ui/SettingsPrimitives";
import { useWorkflowEditorStore } from "./workflowEditorStore";
import type { StateConfigurationSectionProps } from "./StateConfigurationSection";

export function StateTransitionsSection({
  issueType,
  state,
  workflow,
}: StateConfigurationSectionProps) {
  const action = useWorkflowEditorStore((store) => store.action);
  const controlErrors = useWorkflowEditorStore((store) => store.controlErrors);
  const states = useWorkflowEditorStore((store) => store.states);
  const setTransitionPermission = useWorkflowEditorStore((store) => store.setTransitionPermission);
  const setTransitionHandoff = useWorkflowEditorStore((store) => store.setTransitionHandoff);
  const stateId = state.id as string;
  const names = new Map(states.flatMap((candidate) =>
    candidate.id ? [[candidate.id, candidate.name]] : []));
  const transitions = workflow.transitions.filter((edge) =>
    edge.from_state_id === stateId || edge.to_state_id === stateId);

  return (
    <section aria-label={`${state.name} transitions`} className="space-y-3">
      <h2 className="text-base font-semibold text-text-primary">Transitions</h2>
      {transitions.length > 0 ? (
        <ul className="space-y-2">
          {transitions.map((edge) => {
            const direction = edge.from_state_id === stateId ? "Outgoing" : "Incoming";
            const fromName = names.get(edge.from_state_id) ?? edge.from_state_id;
            const toName = names.get(edge.to_state_id) ?? edge.to_state_id;
            const control = `permission:${issueType.id}:${edge.from_state_id}:${edge.to_state_id}`;
            const handoffControl = `handoff:${issueType.id}:${edge.from_state_id}:${edge.to_state_id}`;
            return (
              <li
                key={`${edge.from_state_id}:${edge.to_state_id}`}
                aria-label={`${direction} ${fromName} to ${toName}`}
                className="space-y-2 border border-pane-border p-3"
              >
                <div className="flex flex-wrap items-center gap-3">
                  <span className="text-xs font-bold tracking-wider text-text-muted uppercase">
                    {direction}
                  </span>
                  <span className="min-w-0 flex-1 text-text-primary">
                    {fromName} → {toName}
                  </span>
                  <label className="flex items-center gap-2 text-text-primary">
                    <input
                      type="checkbox"
                      aria-label={`Handoff ${fromName} to ${toName}`}
                      checked={edge.handoff}
                      disabled={action === handoffControl}
                      className={SETTINGS_CHECKBOX_CLASS}
                      onChange={(event) => void setTransitionHandoff(
                        issueType.id,
                        edge.from_state_id,
                        edge.to_state_id,
                        event.target.checked,
                        handoffControl,
                      )}
                    />
                    Handoff
                  </label>
                  <label className="flex items-center gap-2 text-text-primary">
                    <input
                      type="checkbox"
                      aria-label={`Agents may move ${fromName} to ${toName}`}
                      checked={edge.agent_allowed}
                      disabled={action === control}
                      className={SETTINGS_CHECKBOX_CLASS}
                      onChange={(event) => void setTransitionPermission(
                        issueType.id,
                        edge.from_state_id,
                        edge.to_state_id,
                        event.target.checked,
                        control,
                      )}
                    />
                    {edge.agent_allowed ? "Agents + people" : "People only"}
                  </label>
                </div>
                {controlErrors[control] ? (
                  <SettingsStatusLine tone="danger">
                    {controlErrors[control]}
                  </SettingsStatusLine>
                ) : null}
                {controlErrors[handoffControl] ? (
                  <SettingsStatusLine tone="danger">
                    {controlErrors[handoffControl]}
                  </SettingsStatusLine>
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : (
        <p className="text-text-muted">No transitions touch this state.</p>
      )}
    </section>
  );
}
