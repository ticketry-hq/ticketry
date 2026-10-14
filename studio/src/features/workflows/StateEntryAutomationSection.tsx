import {
  SETTINGS_CHECKBOX_CLASS,
  SettingsStatusLine,
} from "../../shared/ui/SettingsPrimitives";
import { validateLaunchBindingOptions } from "./launchBindingValidation";
import { useWorkflowEditorStore } from "./workflowEditorStore";
import type { StateConfigurationSectionProps } from "./StateConfigurationSection";

export function StateEntryAutomationSection({
  issueType,
  state,
  workflow,
}: StateConfigurationSectionProps) {
  const action = useWorkflowEditorStore((store) => store.action);
  const controlErrors = useWorkflowEditorStore((store) => store.controlErrors);
  const providerCapabilities = useWorkflowEditorStore((store) => store.providerCapabilities);
  const setAutoStart = useWorkflowEditorStore((store) => store.setAutoStart);
  const setSubtreeRun = useWorkflowEditorStore((store) => store.setSubtreeRun);
  const binding = workflow.launch_bindings.find((candidate) => candidate.state_id === state.id);
  const stateId = state.id as string;
  const autoControl = `auto:${issueType.id}:${stateId}`;
  const subtreeControl = `subtree:${issueType.id}:${stateId}`;
  const launchIsValid = Boolean(
    binding?.prompt.trim()
      && validateLaunchBindingOptions(binding, providerCapabilities) === null,
  );

  return (
    <section aria-label={`${state.name} entry automation`} className="space-y-3">
      <h2 className="text-base font-semibold text-text-primary">
        Auto-start and Run subtree
      </h2>
      <div className="flex flex-wrap items-center gap-5">
        <label className="flex items-center gap-2 text-text-primary">
          <input
            type="checkbox"
            aria-label={`Auto-start ${state.name}`}
            checked={binding?.auto_start === true}
            disabled={action === autoControl || (!launchIsValid && binding?.auto_start !== true)}
            className={SETTINGS_CHECKBOX_CLASS}
            onChange={(event) => void setAutoStart(
              issueType.id,
              stateId,
              event.target.checked,
              autoControl,
            )}
          />
          Auto-start
        </label>
        <label className="flex items-center gap-2 text-text-primary">
          <input
            type="checkbox"
            aria-label={`Run subtree ${state.name}`}
            checked={binding?.subtree_run_enabled === true}
            disabled={action === subtreeControl}
            className={SETTINGS_CHECKBOX_CLASS}
            onChange={(event) => void setSubtreeRun(
              issueType.id,
              stateId,
              event.target.checked,
              subtreeControl,
            )}
          />
          Run subtree
        </label>
      </div>
      {controlErrors[autoControl] ? (
        <SettingsStatusLine tone="danger">{controlErrors[autoControl]}</SettingsStatusLine>
      ) : null}
      {controlErrors[subtreeControl] ? (
        <SettingsStatusLine tone="danger">{controlErrors[subtreeControl]}</SettingsStatusLine>
      ) : null}
    </section>
  );
}

