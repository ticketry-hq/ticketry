import type { LaunchBindingInput, ScopedWorkflowLaunchBinding } from "../../../shared/api/types";

/** The editable fields of one state's launch configuration. */
export interface LaunchBindingFields {
  prompt: string;
  stageSkills: string[];
  requiredSkills: string[];
  agent: string;
  profile: string;
  model: string;
  reasoning: string;
}

export const EMPTY_FIELDS: LaunchBindingFields = {
  prompt: "",
  stageSkills: [],
  requiredSkills: [],
  agent: "",
  profile: "",
  model: "",
  reasoning: "",
};

/** The stored binding rendered as form fields. */
export function storedFields(binding: ScopedWorkflowLaunchBinding | LaunchBindingInput | null): LaunchBindingFields {
  return {
    prompt: binding?.prompt ?? "",
    stageSkills: binding?.stage_skills ?? [],
    requiredSkills: binding?.required_skills ?? [],
    agent: binding?.agent ?? "",
    profile: binding?.profile ?? "",
    model: binding?.model ?? "",
    reasoning: binding?.reasoning ?? "",
  };
}

export const sameFields = (a: LaunchBindingFields, b: LaunchBindingFields) =>
  a.prompt === b.prompt
  && a.agent === b.agent
  && a.profile === b.profile
  && a.model === b.model
  && a.reasoning === b.reasoning
  && JSON.stringify(a.requiredSkills) === JSON.stringify(b.requiredSkills)
  && a.stageSkills.length === b.stageSkills.length
  && a.stageSkills.every((skill, index) => skill === b.stageSkills[index]);

/** The full current draft, with explicit clears, as the existing write contract. */
export function bindingFromFields(fields: LaunchBindingFields): LaunchBindingInput {
  const optional = (value: string) => value.trim() || null;
  return {
    prompt: fields.prompt,
    stage_skills: fields.stageSkills,
    required_skills: fields.requiredSkills,
    agent: optional(fields.agent),
    profile: optional(fields.profile),
    model: optional(fields.model),
    reasoning: optional(fields.reasoning),
  };
}
