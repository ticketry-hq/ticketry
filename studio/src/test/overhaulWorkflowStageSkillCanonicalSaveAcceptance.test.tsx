import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { LaunchConfigurationForm } from "../features/workflows/LaunchConfigurationForm";
import type { SkillAvailabilityRequest, SkillAvailabilityResult } from "../features/workflows/skillAvailability";
import type { IssueType, LaunchBindingInput, ProviderCapabilities, ScopedWorkflowLaunchBinding, State } from "../shared/api/types";

const codex: ProviderCapabilities = {
  agent: "codex", accepts_model: true, accepts_any_model: false,
  model_aliases: ["gpt-5.6"], model_prefixes: [], reasoning_levels: [],
  model_reasoning_levels: { "gpt-5.6": [] }, supports_unattended: true,
};
const initialBinding: ScopedWorkflowLaunchBinding = {
  state_id: "review", prompt: "Review the change.", required_skills: ["grill-with-docs"],
  stage_skills: [], agent: "codex", profile: null, model: "gpt-5.6", reasoning: null,
  auto_start: false, subtree_run_enabled: false,
};
function availability(request: SkillAvailabilityRequest): SkillAvailabilityResult {
  return {
    status: "checked", code: null, message: null, provider: request.agent ?? "codex",
    searched_roots: ["/home/.codex/skills"],
    skills: request.names.map((requested) => {
      const installed = ["interaction-design", "GRILL-WITH-DOCS"].find((name) =>
        name.toLowerCase() === requested.toLowerCase());
      return {
        requested, status: installed ? "available" : "missing", installed_name: installed ?? null,
        location: installed ? `/home/.codex/skills/${installed}` : null, reason: null,
      };
    }),
  };
}
function openForm(stored: ScopedWorkflowLaunchBinding,
  check: (request: SkillAvailabilityRequest) => Promise<SkillAvailabilityResult>,
  save: (input: LaunchBindingInput) => Promise<unknown>) {
  return render(<LaunchConfigurationForm binding={stored} checkSkillAvailability={check}
    issueType={{ id: "story", name: "Story" } as IssueType}
    state={{ id: "review", name: "Review" } as State} moduleId="module-1"
    providerCapabilities={[codex]} save={save} />);
}
function addSkill(name: string) {
  const input = screen.getByRole("textbox", { name: "Skills" });
  fireEvent.change(input, { target: { value: name } });
  fireEvent.keyDown(input, { key: "Enter" });
}

it("[overhaul-845] the first case-only stage-skill addition persists installed spelling and reopens without a repair edit", async () => {
  let stored = { ...initialBinding };
  const save = vi.fn(async (input: LaunchBindingInput) => {
    stored = { ...stored, ...input, prompt: input.prompt ?? stored.prompt,
      required_skills: input.required_skills ?? stored.required_skills,
      stage_skills: input.stage_skills ?? stored.stage_skills };
  });
  const check = vi.fn(async (request: SkillAvailabilityRequest) => availability(request));
  const view = openForm(stored, check, save);
  await screen.findByText("Available to codex as GRILL-WITH-DOCS");
  expect(save).not.toHaveBeenCalled();

  addSkill("Interaction-design");
  await waitFor(() => expect(save).toHaveBeenCalled());
  expect(stored.stage_skills).toEqual(["interaction-design"]);
  expect(stored.required_skills).toEqual(["grill-with-docs"]);
  view.unmount();
  openForm(stored, check, save);
  const chip = screen.getByRole("listitem", { name: "Skill interaction-design" });
  await waitFor(() => expect(within(chip).getByText("Available to codex")).toBeVisible());
  fireEvent.click(screen.getByRole("button", { name: "Recheck skills" }));
  await waitFor(() => expect(within(chip).getByText("Available to codex")).toBeVisible());
  expect(save).toHaveBeenCalledTimes(1);
});

it("[overhaul-846] editing before the old check completes saves the current spelling and serializes a following prompt edit", async () => {
  let releaseOld!: (result: SkillAvailabilityResult) => void;
  let releaseEdited!: (result: SkillAvailabilityResult) => void;
  const oldCheck = new Promise<SkillAvailabilityResult>((resolve) => { releaseOld = resolve; });
  const editedCheck = new Promise<SkillAvailabilityResult>((resolve) => { releaseEdited = resolve; });
  let stored = { ...initialBinding, stage_skills: ["Interaction-design"] };
  const save = vi.fn(async (input: LaunchBindingInput) => {
    stored = { ...stored, ...input, prompt: input.prompt ?? stored.prompt,
      required_skills: input.required_skills ?? stored.required_skills,
      stage_skills: input.stage_skills ?? stored.stage_skills };
  });
  let holdChecks = true;
  const check = vi.fn(async (request: SkillAvailabilityRequest) => {
    if (holdChecks && request.names[0] === "Interaction-design") {
      return request.names.length === 1 ? oldCheck : editedCheck;
    }
    return availability(request);
  });
  const view = openForm(stored, check, save);
  await waitFor(() => expect(check).toHaveBeenCalledWith(expect.objectContaining({
    names: ["Interaction-design"],
  })));

  addSkill("future-skill");
  await waitFor(() => expect(check).toHaveBeenCalledWith(expect.objectContaining({
    names: ["Interaction-design", "future-skill"],
  })));
  expect(save).not.toHaveBeenCalled();
  const prompt = screen.getByRole("textbox", { name: "Prompt" });
  fireEvent.change(prompt, { target: { value: "Review immediately after saving." } });
  fireEvent.blur(prompt);
  expect(save).not.toHaveBeenCalled();

  await act(async () => {
    holdChecks = false;
    releaseEdited(availability({ moduleId: "module-1", agent: "codex", profile: null,
      names: ["Interaction-design", "future-skill"] }));
  });
  await waitFor(() => expect(save).toHaveBeenCalledTimes(2));
  for (const [saved] of save.mock.calls) {
    expect(saved.stage_skills).toEqual(["interaction-design", "future-skill"]);
    expect(saved.required_skills).toEqual(["grill-with-docs"]);
  }
  expect(stored.prompt).toBe("Review immediately after saving.");
  expect(stored.stage_skills).toEqual(["interaction-design", "future-skill"]);

  await act(async () => releaseOld({ ...availability({ moduleId: "module-1", agent: "codex",
    profile: null, names: ["Interaction-design"] }), skills: [{
    requested: "Interaction-design", status: "missing", installed_name: null,
    location: null, reason: null,
  }] }));
  await waitFor(() => expect(within(screen.getByRole("listitem", { name: "Skill interaction-design" }))
    .getByText("Available to codex")).toBeVisible());
  expect(within(screen.getByRole("listitem", { name: "Skill future-skill" }))
    .getByText("Missing for codex")).toBeVisible();
  expect(save).toHaveBeenCalledTimes(2);

  view.unmount();
  openForm(stored, check, save);
  expect(screen.getByRole("textbox", { name: "Prompt" }))
    .toHaveValue("Review immediately after saving.");
  expect(screen.getByRole("listitem", { name: "Skill interaction-design" })).toBeVisible();
  expect(screen.getByRole("listitem", { name: "Skill future-skill" })).toBeVisible();
});
