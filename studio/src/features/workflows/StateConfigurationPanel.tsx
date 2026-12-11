import { useEffect, useMemo, useState } from "react";
import type { State } from "../../shared/api/types";
import { SettingsStatusLine } from "../../shared/ui/SettingsPrimitives";
import { useStudioStore } from "../projects";
import { useWorkflowEditorStore } from "./workflowEditorStore";
import { useProjectWorkflowSettings } from "./queries/workflowSnapshots";
import { workflowMemberStateIds } from "./workflowMembership";
import { StateConfigurationIssueTypes } from "./StateConfigurationIssueTypes";
import { StateConfigurationSections } from "./StateConfigurationSections";

/**
 * State-scoped policy lives over, rather than inside, a selected Story's
 * workspace. Subsequent configuration slices add their controls here without
 * changing the workspace's terminal and document lifetime.
 */
export function StateConfigurationPanel({
  state,
  onClose,
}: {
  state: State;
  onClose: () => void;
}) {
  const selectedProjectId = useStudioStore((store) => store.selectedProjectId);
  const issueTypes = useWorkflowEditorStore((store) => store.issueTypes);
  const workflows = useProjectWorkflowSettings(selectedProjectId);
  const loading = useWorkflowEditorStore((store) => store.loading);
  const action = useWorkflowEditorStore((store) => store.action);
  const notice = useWorkflowEditorStore((store) => store.notice);
  const error = useWorkflowEditorStore((store) => store.error);
  const load = useWorkflowEditorStore((store) => store.load);
  const loadWorkflows = useWorkflowEditorStore((store) => store.loadWorkflows);
  const [selectedTypeId, setSelectedTypeId] = useState<string | null>(null);
  const stateId = state.id;

  useEffect(() => {
    if (!selectedProjectId) return;
    if (
      useWorkflowEditorStore.getState().projectId === selectedProjectId
      && loading
    ) return;
    let disposed = false;
    const prepare = async () => {
      if (useWorkflowEditorStore.getState().projectId !== selectedProjectId) {
        await load(selectedProjectId);
      }
      if (disposed) return;
      const typeIds = useWorkflowEditorStore.getState().issueTypes
        .filter((type) => type.level === "task")
        .map((type) => type.id);
      await loadWorkflows(typeIds);
    };
    void prepare();
    return () => {
      disposed = true;
    };
  }, [load, loadWorkflows, loading, selectedProjectId]);

  const eligibleTypes = useMemo(() => {
    if (!stateId) return [];
    return [...issueTypes]
      .filter((type) => type.level === "task")
      .sort((left, right) => left.sort_order - right.sort_order || left.id.localeCompare(right.id))
      .filter((type) => {
        const workflow = workflows[type.id];
        return workflow ? workflowMemberStateIds(workflow).has(stateId) : false;
      });
  }, [issueTypes, stateId, workflows]);
  const defaultTypeId = eligibleTypes.find((type) => type.name === "Story")?.id
    ?? eligibleTypes[0]?.id
    ?? null;

  useEffect(() => {
    setSelectedTypeId(defaultTypeId);
  }, [defaultTypeId, stateId]);

  const selectedType = eligibleTypes.find((type) => type.id === selectedTypeId)
    ?? null;
  const selectedWorkflow = selectedType ? workflows[selectedType.id] : undefined;
  const pendingWorkflows = issueTypes.some((type) =>
    type.level === "task" && !workflows[type.id]);
  const isLoading = !error && (
    loading || action?.startsWith("load:") || pendingWorkflows
  );

  return (
    <section
      aria-label={`${state.name} state configuration`}
      data-testid="state-configuration-panel"
      data-native-terminal-overlay
      className="absolute inset-0 z-[60] overflow-y-auto bg-pane-panel p-4 text-sm"
    >
      <header className="flex items-center justify-between gap-4 border-b border-pane-border pb-3">
        <div>
          <p className="text-xs font-bold tracking-wider text-text-muted uppercase">
            State configuration
          </p>
          <h1 className="text-lg font-bold text-text-primary">{state.name}</h1>
        </div>
        <button
          type="button"
          aria-label={`Close ${state.name} state configuration`}
          onClick={onClose}
          className="px-2 py-1 text-lg leading-none text-text-muted hover:bg-pane-title hover:text-text-primary"
        >
          ×
        </button>
      </header>
      {error ? (
        <SettingsStatusLine className="mt-4" tone="danger">
          {error}
        </SettingsStatusLine>
      ) : isLoading ? (
        <p className="mt-4 text-text-muted">Loading workflow policy…</p>
      ) : eligibleTypes.length === 0 ? (
        <p className="mt-4 text-text-muted">
          No workflow is available for this state.
        </p>
      ) : selectedType && selectedWorkflow && stateId ? (
        <div key={`${selectedType.id}:${stateId}`} className="mt-4 space-y-5">
          <StateConfigurationIssueTypes
            state={state}
            types={eligibleTypes}
            selectedTypeId={selectedType.id}
            onSelectType={setSelectedTypeId}
          />
          <StateConfigurationSections
            issueType={selectedType}
            state={state}
            workflow={selectedWorkflow}
          />
        </div>
      ) : null}
      {notice ? (
        <SettingsStatusLine className="mt-4" tone="attention">
          {notice}
        </SettingsStatusLine>
      ) : null}
    </section>
  );
}
