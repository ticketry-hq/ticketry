import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { useModalStore } from "../app/modal/modalStore";
import { getProjectsSnapshot, seedProjects } from "../features/projects";
import { AddProject } from "../features/studio/modals/AddProject";
import { resetStudioApolloClient } from "../shared/apollo/client";
import { installScriptedGraphQlTransport } from "./scriptedGraphQlTransport";

afterEach(async () => {
  useModalStore.setState({ modalStack: [] });
  await resetStudioApolloClient();
});

const unavailable = "Projects read unavailable";
const created = {
  __typename: "WorktrackerProject",
  id: "p2",
  name: "Two",
  slug: "TWO",
  description: "",
};
const projectsAnswer = {
  projects: {
    __typename: "WorktrackerProjectConnection",
    nodes: [
      { ...created, id: "p1", name: "One", slug: "ONE", created_at: "2026-10-01T00:00:00Z" },
      { ...created, created_at: "2026-10-12T00:00:00Z" },
    ],
  },
};

function openAddProject() {
  seedProjects([{ id: "p1", name: "One", slug: "ONE", description: "" }]);
  useModalStore.setState({ modalStack: [{ type: "add-project" }] });
  render(<AddProject />);
  fireEvent.change(screen.getByPlaceholderText("Project name"), { target: { value: "Two" } });
  fireEvent.change(screen.getByPlaceholderText("Project key"), { target: { value: "TWO" } });
}

async function createWithFailedRefresh() {
  const transport = installScriptedGraphQlTransport();
  transport
    .answerNext("CreateWorkTrackerProject", { create_project: created })
    .failNext("WorkTrackerProjects", "worktracker_read_unavailable", unavailable);
  openAddProject();
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  await screen.findByRole("status");
  return transport;
}

/**
 * A committed create_project whose WorkTrackerProjects refresh fails has
 * saved the project. Add Project must say so, stop offering the create, and
 * recover only by re-reading the projects list — a second create would hit a
 * duplicate-slug conflict for a project that already exists.
 */
describe("Add Project when only the projects refresh fails", () => {
  it("reports the project as created and stops offering another create", async () => {
    await createWithFailedRefresh();

    expect(screen.getByRole("status")).toHaveTextContent(
      `Project created. The project list could not refresh: ${unavailable}`,
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Create" })).not.toBeInTheDocument();
    expect(screen.getByPlaceholderText("Project name")).toHaveAttribute("readonly");
    expect(screen.getByPlaceholderText("Project key")).toHaveAttribute("readonly");
    expect(useModalStore.getState().modalStack).toEqual([{ type: "add-project" }]);
  });

  it("recovers by re-reading the projects list, never by sending a second create", async () => {
    const transport = await createWithFailedRefresh();
    transport.answerNext("WorkTrackerProjects", projectsAnswer);

    fireEvent.click(screen.getByRole("button", { name: "Reload projects" }));

    await waitFor(() => expect(useModalStore.getState().modalStack).toEqual([]));
    expect(transport.operationNames()).toEqual([
      "CreateWorkTrackerProject",
      "WorkTrackerProjects",
      "WorkTrackerProjects",
    ]);
    expect(getProjectsSnapshot().map((project) => project.slug)).toEqual(["ONE", "TWO"]);
  });

  it("keeps the saved state and the read-only recovery when the reload fails again", async () => {
    const transport = await createWithFailedRefresh();
    transport.failNext("WorkTrackerProjects", "worktracker_read_unavailable", "Still unavailable");

    fireEvent.click(screen.getByRole("button", { name: "Reload projects" }));

    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(
      "Project created. The project list could not refresh: Still unavailable",
    ));
    expect(screen.getByRole("button", { name: "Reload projects" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "Create" })).not.toBeInTheDocument();
    expect(transport.operationNames()).toEqual([
      "CreateWorkTrackerProject",
      "WorkTrackerProjects",
      "WorkTrackerProjects",
    ]);
    expect(useModalStore.getState().modalStack).toEqual([{ type: "add-project" }]);
  });

  it("still keeps the form editable with its error when the create itself is refused", async () => {
    const transport = installScriptedGraphQlTransport();
    transport.failNext("CreateWorkTrackerProject", "conflict", "Slug already exists");
    openAddProject();

    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Slug already exists");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Create" })).toBeEnabled();
    expect(screen.getByPlaceholderText("Project key")).not.toHaveAttribute("readonly");
    expect(transport.operationNames()).toEqual(["CreateWorkTrackerProject"]);
  });
});
