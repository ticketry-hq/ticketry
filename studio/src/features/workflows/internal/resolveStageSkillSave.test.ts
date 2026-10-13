import { afterEach, expect, it, vi } from "vitest";
import type { LaunchBindingInput } from "../../../shared/api/types";
import type { SkillAvailabilityResult } from "../skillAvailability";
import { STAGE_SKILL_SAVE_CHECK_TIMEOUT_MS, resolveStageSkillSave } from "./resolveStageSkillSave";

const input: LaunchBindingInput = {
  prompt: "Review.", stage_skills: ["Interaction-design", "future-skill"],
  required_skills: ["GRILL-WITH-DOCS"], agent: "codex", profile: null, model: null, reasoning: null,
};
const checked: SkillAvailabilityResult = {
  status: "checked", code: null, message: null, provider: "codex", searched_roots: [],
  skills: [
    { requested: "Interaction-design", status: "available", installed_name: "interaction-design", location: null, reason: null },
    { requested: "future-skill", status: "missing", installed_name: null, location: null, reason: null },
  ],
};

afterEach(() => { vi.useRealTimers(); });

it("saves installed spelling for the submitted list and leaves Required skills untouched", async () => {
  const check = vi.fn(async () => checked);
  await expect(resolveStageSkillSave(input, check, "module-1")).resolves.toEqual({
    ...input, stage_skills: ["interaction-design", "future-skill"],
  });
  expect(check).toHaveBeenCalledWith(expect.objectContaining({ names: input.stage_skills }));
});

it("saves the entered names when the check fails", async () => {
  await expect(resolveStageSkillSave(input, async () => { throw new Error("offline"); }, "module-1"))
    .resolves.toEqual(input);
});

it("saves the entered names when the check never completes", async () => {
  vi.useFakeTimers();
  const resolved = resolveStageSkillSave(input, () => new Promise<never>(() => {}), "module-1");
  await vi.advanceTimersByTimeAsync(STAGE_SKILL_SAVE_CHECK_TIMEOUT_MS);
  await expect(resolved).resolves.toEqual(input);
});

it("saves without checking when no module folder supplies skill roots", async () => {
  const check = vi.fn(async () => checked);
  await expect(resolveStageSkillSave(input, check, null)).resolves.toEqual(input);
  expect(check).not.toHaveBeenCalled();
});
