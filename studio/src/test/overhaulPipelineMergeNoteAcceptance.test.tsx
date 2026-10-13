import { render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { LaunchConfigurationForm } from "../features/workflows/LaunchConfigurationForm";
import type { IssueType, State } from "../shared/api/types";
const edition = vi.hoisted(() => ({ core: true }));
vi.mock("../shared/config/edition", () => ({ editionHas: (capability: string) => capability === "stagePipelines" && edition.core }));

it("[overhaul-893] shows the system Merge note in core without writing a launch binding", () => {
  const save = vi.fn(async () => undefined);
  const props = { issueType: { id: "implementation", name: "Implementation" } as IssueType,
    state: { id: "implement", name: "Implement" } as State, providerCapabilities: [], save };
  edition.core = true;
  const core = render(<LaunchConfigurationForm {...props} />);
  expect(screen.getByText("Parallel subtree runs append a Merge step.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /merge/i })).not.toBeInTheDocument();
  expect(save).not.toHaveBeenCalled();
  core.unmount();
  edition.core = false;
  render(<LaunchConfigurationForm {...props} />);
  expect(screen.queryByText("Parallel subtree runs append a Merge step.")).not.toBeInTheDocument();
  expect(save).not.toHaveBeenCalled();
});
