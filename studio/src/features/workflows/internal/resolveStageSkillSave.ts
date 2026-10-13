import type { LaunchBindingInput } from "../../../shared/api/types";
import {
  canonicalSkillNames,
  type SkillAvailabilityCheck,
  type SkillAvailabilityResult,
} from "../skillAvailability";

/** How long a save waits on its availability check before saving names as entered. */
export const STAGE_SKILL_SAVE_CHECK_TIMEOUT_MS = 5_000;

/** Resolve the exact submitted list independently of read-only chip checks. */
export async function resolveStageSkillSave(
  input: LaunchBindingInput,
  check?: SkillAvailabilityCheck,
  moduleId?: string | null,
): Promise<LaunchBindingInput> {
  const names = input.stage_skills ?? [];
  let result: SkillAvailabilityResult | null = null;
  if (check && moduleId && names.length > 0) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      // Availability is advisory: a failed or stalled check must not hold the
      // serialized save queue, so either one saves the names as entered.
      result = await Promise.race([
        check({ moduleId, agent: input.agent ?? null, profile: input.profile ?? null, names }),
        new Promise<null>((resolve) => {
          timer = setTimeout(() => resolve(null), STAGE_SKILL_SAVE_CHECK_TIMEOUT_MS);
        }),
      ]);
    } catch {
      result = null;
    } finally {
      clearTimeout(timer);
    }
  }
  return { ...input, stage_skills: canonicalSkillNames(names, result) };
}
