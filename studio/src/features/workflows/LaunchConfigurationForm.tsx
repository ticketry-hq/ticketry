import { bindingFromFields, EMPTY_FIELDS, sameFields, storedFields, type LaunchBindingFields } from "./internal/launchBindingEditorFields";
import { useMemo, useRef } from "react";
import { editionHas } from "../../shared/config/edition";

import type {
  IssueType,
  LaunchBindingInput,
  ProviderCapabilities,
  ScopedWorkflowLaunchBinding,
  State,
} from "../../shared/api/types";
import {
  saveErrorMessage,
  useEditorLifecycle,
} from "../../shared/editorLifecycle";
import {
  LaunchDefaultPicker,
  type LaunchDefaultPickerValue,
} from "./LaunchDefaultPicker";
import { resolveStageSkillSave } from "./internal/resolveStageSkillSave";
import { useSkillAvailability, type SkillAvailabilityCheck } from "./skillAvailability";
import { validateLaunchBindingOptions } from "./launchBindingValidation";
import { getCodexProfilesSnapshot } from "./providerQueries";
import { StageSkillsField } from "./StageSkillsField";
import {
  SETTINGS_FIELD_CLASS,
  SettingsStatusLine,
} from "../../shared/ui/SettingsPrimitives";

interface LaunchConfigurationFormProps {
  /**
   * The stored binding. `null` when the workflow settings arrived without one
   * for this state; `undefined` while they have not arrived.
   */
  binding?: ScopedWorkflowLaunchBinding | null;
  checkSkillAvailability?: SkillAvailabilityCheck;
  launchDefaultKey?: string;
  moduleId?: string | null;
  error?: string;
  issueType: IssueType;
  providerCapabilities: ProviderCapabilities[];
  promptRows?: number;
  save: (binding: LaunchBindingInput) => Promise<unknown>;
  state: State;
}

const optional = (value: string) => value.trim() || null;

export function LaunchConfigurationForm({
  binding,
  checkSkillAvailability,
  launchDefaultKey,
  moduleId,
  error,
  issueType,
  promptRows = 4,
  providerCapabilities,
  save,
  state,
}: LaunchConfigurationFormProps) {
  const identity = `${issueType.id}:${state.id}`;
  const stageEdit = useRef({ identity, edited: false });
  if (stageEdit.current.identity !== identity) stageEdit.current = { identity, edited: false };
  const authoritative = useMemo(
    () => binding === undefined ? undefined : storedFields(binding),
    [binding],
  );
  const editor = useEditorLifecycle<LaunchBindingFields, { binding: LaunchBindingInput; resolveStageSkills: boolean }>({
    identity,
    authoritative,
    equals: sameFields,
    empty: EMPTY_FIELDS,
    mode: "autosave",
    validate: (draft) => validateLaunchBindingOptions(bindingFromFields(draft), providerCapabilities)?.message ?? null,
    // A save that did not land (a failure, or a stale revision that reloaded
    // the latest policy instead) resolves `null`, so nothing is marked saved.
    save: async ({ binding: input, resolveStageSkills }) => {
      const prepared = resolveStageSkills ? await resolveStageSkillSave(input, checkSkillAvailability, moduleId) : input;
      const saved = await save(prepared);
      return saved === null ? null : prepared;
    },
    savedDraft: ({ binding }, result) => storedFields((result ?? binding) as LaunchBindingInput),
  });
  const fields = editor.draft;
  const { prompt, stageSkills, requiredSkills, agent, profile, model, reasoning } = fields;

  const apply = (binding: LaunchBindingInput) => editor.save({ binding, resolveStageSkills: stageEdit.current.edited });
  const skillAvailability = useSkillAvailability({ check: checkSkillAvailability, moduleId, agent, profile, names: stageSkills, launchDefaultKey });
  const requiredAvailability = useSkillAvailability({ check: checkSkillAvailability, moduleId, agent, profile, names: requiredSkills, launchDefaultKey });

  const input = useMemo(() => bindingFromFields(fields), [fields]);
  const validationError = validateLaunchBindingOptions(input, providerCapabilities);
  const { outcome } = editor.status;
  const failure = outcome.kind === "failed" ? saveErrorMessage(outcome.error) : null;
  const pickerValue = useMemo<LaunchDefaultPickerValue>(() => ({
    provider: agent,
    profile,
    model,
    reasoning,
  }), [agent, model, profile, reasoning]);

  const updatePicker = (next: LaunchDefaultPickerValue) => {
    editor.edit((current) => ({
      ...current,
      agent: next.provider,
      profile: next.profile,
      model: next.model,
      reasoning: next.reasoning,
    }));
  };
  const commitPicker = (next: LaunchDefaultPickerValue) => {
    // Built from `next`, not from the `input` memo. `updatePicker`'s setState
    // calls have not been applied yet in this same event, so merging a patch
    // into `input` would carry the *previous* render's values — writing the
    // old reasoning alongside the new provider, a pair the server 422s.
    void apply({
      prompt,
      stage_skills: stageSkills,
    required_skills: requiredSkills,
      agent: optional(next.provider),
      profile: optional(next.profile),
      model: optional(next.model),
      reasoning: optional(next.reasoning),
    });
  };

  return (
    <form
      aria-label={`${issueType.name} · ${state.name} launch configuration`}
      className="mt-3 space-y-3"
      onSubmit={(event) => event.preventDefault()}
    >
      {editionHas("stagePipelines") ? (
        <p className="text-sm text-text-muted" data-testid="parallel-subtree-merge-note">
          Parallel subtree runs append a Merge step.
        </p>
      ) : null}
      <label className="grid gap-1 text-sm text-text-muted">
        Prompt
        <textarea
          aria-label="Prompt"
          value={prompt}
          rows={promptRows}
          onChange={(event) => {
            const next = event.target.value;
            editor.edit((current) => ({ ...current, prompt: next }));
          }}
          onBlur={() => void apply(input)}
          className={`${SETTINGS_FIELD_CLASS} w-full resize-y`}
          placeholder="No prompt configured"
        />
      </label>

      <StageSkillsField
        availability={checkSkillAvailability ? skillAvailability : undefined}
        skills={stageSkills}
        onChange={(nextStageSkills) => {
          stageEdit.current.edited = true;
          editor.edit((current) => ({ ...current, stageSkills: nextStageSkills }));
          void apply({
            ...input,
            stage_skills: nextStageSkills,
          });
        }}
      />

      <StageSkillsField
        kind="required"
        availability={checkSkillAvailability ? requiredAvailability : undefined}
        skills={requiredSkills}
        onChange={(edited) => {
          editor.edit((current) => ({ ...current, requiredSkills: edited }));
          void apply({ ...input, required_skills: edited });
        }}
      />

      <LaunchDefaultPicker
        providerCapabilities={providerCapabilities}
        codexProfiles={getCodexProfilesSnapshot()}
        value={pickerValue}
        onChange={updatePicker}
        onCommit={commitPicker}
      />

      {validationError || error || failure ? (
        <SettingsStatusLine tone="danger">
          {validationError?.message ?? (error || failure)}
        </SettingsStatusLine>
      ) : null}
      {editor.status.saving ? <p className="text-sm text-text-muted">Applying…</p> : null}
      <p className="text-sm text-text-muted">
        Changes apply when a field is changed or left.
      </p>
    </form>
  );
}
