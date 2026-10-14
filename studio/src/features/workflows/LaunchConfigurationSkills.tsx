import { StageSkillsField } from "./StageSkillsField";
import type { SkillAvailabilityView } from "./skillAvailability";

/** Both skill lists share the launch binding's save queue and draft owner. */
export function LaunchConfigurationSkills({
  stageSkills,
  requiredSkills,
  skillAvailability,
  requiredAvailability,
  onStageSkillsChange,
  onRequiredSkillsChange,
}: {
  stageSkills: string[];
  requiredSkills: string[];
  skillAvailability?: SkillAvailabilityView;
  requiredAvailability?: SkillAvailabilityView;
  onStageSkillsChange: (skills: string[]) => void;
  onRequiredSkillsChange: (skills: string[]) => void;
}) {
  return (
    <>
      <StageSkillsField
        availability={skillAvailability}
        skills={stageSkills}
        onChange={onStageSkillsChange}
      />
      <StageSkillsField
        kind="required"
        availability={requiredAvailability}
        skills={requiredSkills}
        onChange={onRequiredSkillsChange}
      />
    </>
  );
}
