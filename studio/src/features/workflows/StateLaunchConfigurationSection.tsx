import { StageStartChoices } from "../agent-start";
import { LaunchConfigurationForm } from "./LaunchConfigurationForm";
import { useClientStore } from "../../state/clientStore";
import { useProviderCatalogQuery } from "./providerQueries";
import { checkStageSkillAvailability } from "./skillAvailability";
import { useWorkflowEditorStore } from "./workflowEditorStore";
import type { StateConfigurationSectionProps } from "./StateConfigurationSection";

export function StateLaunchConfigurationSection({
  issueType,
  state,
  workflow,
}: StateConfigurationSectionProps) {
  const moduleId = useClientStore((store) => store.selectedModuleId);
  const globalDefault = useProviderCatalogQuery().data?.global_default ?? null;
  const providerCapabilities = useWorkflowEditorStore((store) => store.providerCapabilities);
  const controlErrors = useWorkflowEditorStore((store) => store.controlErrors);
  const upsertLaunchBinding = useWorkflowEditorStore((store) => store.upsertLaunchBinding);
  const stateId = state.id as string;
  const control = `launch:${issueType.id}:${stateId}`;
  const binding = workflow.launch_bindings.find((candidate) => candidate.state_id === stateId);

  return (
    <section aria-label={`${state.name} launch configuration`}>
      <h2 className="text-base font-semibold text-text-primary">
        Launch configuration
      </h2>
      <LaunchConfigurationForm
        binding={binding ?? null}
        checkSkillAvailability={checkStageSkillAvailability}
        error={controlErrors[control]}
        issueType={issueType}
        launchDefaultKey={JSON.stringify(globalDefault)}
        moduleId={moduleId}
        promptRows={14}
        providerCapabilities={providerCapabilities}
        save={(input) => upsertLaunchBinding(issueType.id, stateId, input, control)}
        state={state}
      />
      {binding ? (
        <div className="mt-4">
          <StageStartChoices
            key={`${issueType.id}:${stateId}`}
            issueTypeId={issueType.id}
            stateId={stateId}
            stageName={state.name}
          />
        </div>
      ) : null}
    </section>
  );
}
