import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import { useStudioStore } from "../features/projects";
import { LaunchConfigurationForm } from "../features/workflows/LaunchConfigurationForm";
import { StateConfigurationPanel } from "../features/workflows/StateConfigurationPanel";
import { useProjectWorkflowSettings } from "../features/workflows/queries/workflowSnapshots";
import { readWorkflowSettings } from "../features/workflows/queries/readTransport";
import { useWorkflowEditorStore } from "../features/workflows/workflowEditorStore";
import { initializeStudioRuntime } from "../runtime";
import { createBrowserRuntime } from "../runtime/browserRuntime";
import { createDesktopRuntime } from "../runtime/desktopRuntime";
import type { ProviderCapabilities } from "../shared/api/types";

// The launch configuration form autosaves through the shared editor lifecycle
// (CODING-2919). These cases drive it over the GraphQL runtime transport stub,
// with deferred responses deciding when each write and refresh lands.

const PROJECT = "project-1";
const TYPE = "story";

const startup = {
  serviceHealth: { state: "ready", service: "backend", message: null, logPointer: null },
  initialNotices: [],
};

const issueType = {
  id: TYPE, project: PROJECT, name: "Story", level: "task" as const, color: "",
  sort_order: 0, start_state: "build", workflow_revision: 8, is_pathfind: false,
  created_at: "", updated_at: "",
};
const states = [
  { id: "build", name: "Build", sort_order: 0 },
  { id: "review", name: "Review", sort_order: 1 },
].map((row) => ({
  ...row, project: PROJECT, group: "started", color: "", is_protected: false,
  created_at: "", updated_at: "",
}));

const capabilities: ProviderCapabilities[] = [
  {
    agent: "codex", accepts_model: true, accepts_any_model: false,
    model_aliases: ["gpt-5.6-luna"], model_prefixes: [], reasoning_levels: ["medium", "high"],
  },
  {
    agent: "claude", accepts_model: true, accepts_any_model: false,
    model_aliases: ["opus"], model_prefixes: [], reasoning_levels: ["medium", "high"],
  },
];

interface StoredBinding {
  prompt: string;
  stageSkills: string[];
  modelId: string | null;
  reasoningId: string | null;
}

interface Request {
  operationName: string;
  variables: Record<string, unknown>;
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}

function catalog(revision: number, bindings: Record<string, StoredBinding>) {
  const provider = (id: string, slug: string) => ({
    __typename: "WorktrackerProvider", id, slug, activated: true, supports_unattended: true,
  });
  const reasoningLevels = {
    __typename: "WorktrackerAgentmodelreasoninglevelConnection",
    nodes: [
      { __typename: "WorktrackerAgentmodelreasoninglevel", id: 1, reasoning_level_id: "reasoning-medium" },
      { __typename: "WorktrackerAgentmodelreasoninglevel", id: 2, reasoning_level_id: "reasoning-high" },
    ],
  };
  const providers = [provider("provider-codex", "codex"), provider("provider-claude", "claude")];
  return {
    __typename: "WorkTrackerProjectOpen",
    project: { __typename: "WorktrackerProjectConnection", nodes: [{
      __typename: "WorktrackerProject", id: PROJECT, name: "Project", slug: "PROJECT",
      description: "", created_at: "",
    }] },
    modules: { __typename: "WorktrackerIssueConnection", nodes: [] },
    module_presentations: { __typename: "WorktrackerModulepresentationConnection", nodes: [] },
    states: {
      __typename: "WorktrackerStateConnection",
      nodes: states.map((state) => ({ __typename: "WorktrackerState", ...state })),
    },
    issue_types: { __typename: "WorktrackerIssuetypeConnection", nodes: [{
      __typename: "WorktrackerIssuetype", ...issueType, workflow_revision: revision,
      transitions: { __typename: "WorktrackerIssuetypetransitionConnection", nodes: [{
        __typename: "WorktrackerIssuetypetransition", id: 1, issue_type: TYPE,
        from_state: "build", to_state: "review", agent_allowed: true, handoff: false,
        fromState: { __typename: "WorktrackerState", id: "build", sort_order: 0 },
        toState: { __typename: "WorktrackerState", id: "review", sort_order: 1 },
      }] },
      launch_bindings: {
        __typename: "WorktrackerLaunchbindingConnection",
        nodes: Object.entries(bindings).map(([stateId, binding], index) => ({
          __typename: "WorktrackerLaunchbinding", pipeline: null, id: index + 1, issue_type: TYPE,
          state: stateId, prompt: binding.prompt, required_skills: [],
          stage_skills: binding.stageSkills, model: binding.modelId,
          reasoning: binding.reasoningId, profile: null, auto_start: false,
          subtree_run_enabled: false, created_at: "", updated_at: "",
          state_record: {
            __typename: "WorktrackerState", id: stateId,
            sort_order: states.find((state) => state.id === stateId)?.sort_order ?? 0,
          },
        })),
      },
    }] },
    provider_catalog: {
      __typename: "ProviderCatalog",
      configurable_providers: providers,
      providers,
      agent_models: [
        { __typename: "WorktrackerAgentmodel", id: "model-luna", provider: "provider-codex", name: "gpt-5.6-luna", reasoning_levels: reasoningLevels },
        { __typename: "WorktrackerAgentmodel", id: "model-opus", provider: "provider-claude", name: "opus", reasoning_levels: reasoningLevels },
      ],
      reasoning_levels: [
        { __typename: "WorktrackerReasoninglevel", id: "reasoning-medium", name: "medium" },
        { __typename: "WorktrackerReasoninglevel", id: "reasoning-high", name: "high" },
      ],
      codex_profiles: [],
      global_default: null,
    },
  };
}

/**
 * A revision-checked launch-binding server. `hold` makes the next matching
 * request wait until the test releases it, so a write or a refresh can be kept
 * in flight across an edit or a state switch.
 */
function launchBindingServer() {
  let revision = 8;
  const bindings: Record<string, StoredBinding> = {
    build: { prompt: "Build it.", stageSkills: [], modelId: "model-luna", reasoningId: "reasoning-medium" },
    review: { prompt: "Review it.", stageSkills: ["review"], modelId: "model-luna", reasoningId: "reasoning-high" },
  };
  const writes: Record<string, unknown>[] = [];
  const held = new Map<string, { started: ReturnType<typeof deferred<void>>; release: ReturnType<typeof deferred<void>> }>();
  let failNextWrite: string | null = null;

  const pause = async (operation: string) => {
    const gate = held.get(operation);
    if (!gate) return;
    held.delete(operation);
    gate.started.resolve();
    await gate.release.promise;
  };

  const execute = vi.fn(async (encoded: string) => {
    const request = JSON.parse(encoded) as Request;
    if (request.operationName === "WorkTrackerProjectOpen") {
      await pause("read");
      return JSON.stringify({ data: catalog(revision, bindings) });
    }
    if (request.operationName !== "UpsertWorkTrackerLaunchBinding") {
      throw new Error(`Unexpected operation ${request.operationName}`);
    }
    const variables = request.variables;
    writes.push(variables);
    await pause("write");
    if (failNextWrite) {
      const message = failNextWrite;
      failNextWrite = null;
      return JSON.stringify({ data: null, errors: [{ message }] });
    }
    if (variables.workflowRevision !== revision) {
      return JSON.stringify({
        data: null,
        errors: [{
          message: "Workflow revision is stale; read the current workflow and retry.",
          extensions: { code: "stale_revision" },
        }],
      });
    }
    const stateId = variables.stateId as string;
    const current = bindings[stateId];
    bindings[stateId] = {
      prompt: (variables.prompt as string | undefined) ?? current.prompt,
      stageSkills: (variables.stageSkills as string[] | undefined) ?? current.stageSkills,
      modelId: variables.modelId as string | null,
      reasoningId: variables.reasoningId as string | null,
    };
    revision += 1;
    return JSON.stringify({ data: { upsert_issue_type_launch_binding: {
      id: Object.keys(bindings).indexOf(stateId) + 1,
      profile: null,
      stage_skills: bindings[stateId].stageSkills,
    } } });
  });

  return {
    execute,
    writes,
    bindings,
    revision: () => revision,
    /** Hold the next read or write; resolves once it reaches the server. */
    hold(operation: "read" | "write") {
      const gate = { started: deferred<void>(), release: deferred<void>() };
      held.set(operation, gate);
      return {
        started: gate.started.promise,
        release: () => gate.release.resolve(),
      };
    },
    failNextWrite(message: string) {
      failNextWrite = message;
    },
  };
}

async function installServer(server: ReturnType<typeof launchBindingServer>) {
  initializeStudioRuntime(await createDesktopRuntime({
    invoke: vi.fn().mockResolvedValue(startup),
    createGraphQlProxy: () => ({
      graphql_execute: server.execute,
      graphql_subscribe: vi.fn(),
      graphql_unsubscribe: vi.fn(),
    }),
  }));
  useStudioStore.setState({ selectedProjectId: PROJECT });
  useWorkflowEditorStore.setState({
    projectId: PROJECT,
    issueTypes: [issueType],
    states,
    stateWorkItemCounts: {},
    selectedTypeId: TYPE,
    stagedStateIds: {},
    loading: false,
    action: null,
    notice: null,
    error: null,
    controlErrors: {},
  });
}

/**
 * One launch configuration form reused across states, wired to the workflow
 * editor store the way the State configuration surfaces wire it. The binding is
 * absent until the workflow read lands, then `null` when none is stored.
 */
function LaunchFormHost({ stateId }: { stateId: string }) {
  const workflow = useProjectWorkflowSettings(PROJECT)[TYPE];
  const controlErrors = useWorkflowEditorStore((store) => store.controlErrors);
  const upsertLaunchBinding = useWorkflowEditorStore((store) => store.upsertLaunchBinding);
  const state = states.find((row) => row.id === stateId)!;
  const control = `launch:${TYPE}:${stateId}`;
  return (
    <LaunchConfigurationForm
      binding={workflow
        ? workflow.launch_bindings.find((row) => row.state_id === stateId) ?? null
        : undefined}
      error={controlErrors[control]}
      issueType={issueType}
      providerCapabilities={capabilities}
      save={(input) => upsertLaunchBinding(TYPE, stateId, input, control)}
      state={state}
    />
  );
}

const prompt = () => screen.getByLabelText("Prompt");

function typePrompt(value: string) {
  fireEvent.change(prompt(), { target: { value } });
}

function leavePrompt(value: string) {
  typePrompt(value);
  fireEvent.blur(prompt());
}

afterEach(() => {
  initializeStudioRuntime(createBrowserRuntime({ environment: {} }));
});

it("[overhaul-877] switching state while dirty shows the new state's stored values", async () => {
  const server = launchBindingServer();
  await installServer(server);
  await readWorkflowSettings(PROJECT, TYPE);
  const view = render(<LaunchFormHost stateId="build" />);
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));

  typePrompt("Build it, but unsaved.");
  view.rerender(<LaunchFormHost stateId="review" />);

  expect(prompt()).toHaveValue("Review it.");
  expect(screen.getByRole("combobox", { name: "Reasoning" })).toHaveValue("high");
  expect(screen.getByText("review")).toBeVisible();

  view.rerender(<LaunchFormHost stateId="build" />);
  expect(prompt()).toHaveValue("Build it.");
  expect(screen.getByRole("combobox", { name: "Reasoning" })).toHaveValue("medium");
  expect(server.writes).toHaveLength(0);
});

it("[overhaul-878] a late save for the previous state leaves the visible state's fields and Applying… alone", async () => {
  const server = launchBindingServer();
  await installServer(server);
  await readWorkflowSettings(PROJECT, TYPE);
  const view = render(<LaunchFormHost stateId="build" />);
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));

  const write = server.hold("write");
  leavePrompt("Build it, carefully.");
  await act(async () => write.started);
  expect(screen.getByText("Applying…")).toBeVisible();

  view.rerender(<LaunchFormHost stateId="review" />);
  expect(prompt()).toHaveValue("Review it.");
  await waitFor(() => expect(screen.queryByText("Applying…")).not.toBeInTheDocument());
  typePrompt("Review it, twice.");

  await act(async () => write.release());
  await waitFor(() => expect(server.revision()).toBe(9));
  await waitFor(() => expect(useWorkflowEditorStore.getState().action).toBeNull());

  expect(prompt()).toHaveValue("Review it, twice.");
  expect(screen.queryByText("Applying…")).not.toBeInTheDocument();
  expect(server.writes).toHaveLength(1);
  expect(server.writes[0]).toEqual(expect.objectContaining({
    stateId: "build", prompt: "Build it, carefully.", workflowRevision: 8,
  }));

  view.rerender(<LaunchFormHost stateId="build" />);
  expect(prompt()).toHaveValue("Build it, carefully.");
});

it("[overhaul-879] delayed hydration saves the stored prompt together with a provider change", async () => {
  const server = launchBindingServer();
  await installServer(server);
  const read = server.hold("read");
  render(<LaunchFormHost stateId="build" />);
  await act(async () => read.started);

  expect(prompt()).toHaveValue("");
  fireEvent.change(screen.getByRole("combobox", { name: "Agent/provider" }), {
    target: { value: "claude" },
  });
  await act(async () => undefined);
  expect(server.writes).toHaveLength(0);

  await act(async () => read.release());
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));
  expect(screen.getByRole("combobox", { name: "Agent/provider" })).toHaveValue("codex");

  fireEvent.change(screen.getByRole("combobox", { name: "Agent/provider" }), {
    target: { value: "claude" },
  });
  await waitFor(() => expect(server.writes).toHaveLength(1));
  expect(server.writes[0]).toEqual(expect.objectContaining({
    stateId: "build", prompt: "Build it.", modelId: "model-opus", reasoningId: null,
  }));
  await waitFor(() => expect(server.bindings.build.modelId).toBe("model-opus"));
  expect(server.bindings.build.prompt).toBe("Build it.");
});

it("[overhaul-880] an autosave burst sends one request at a time, ending with the latest value against the refreshed revision", async () => {
  const server = launchBindingServer();
  await installServer(server);
  await readWorkflowSettings(PROJECT, TYPE);
  const view = render(<StateConfigurationPanel state={states[0]} onClose={vi.fn()} />);
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));

  const write = server.hold("write");
  leavePrompt("Build A.");
  await act(async () => write.started);
  leavePrompt("Build AB.");
  leavePrompt("Build ABC.");
  await act(async () => undefined);
  expect(server.writes).toHaveLength(1);
  expect(screen.getByText("Applying…")).toBeVisible();

  await act(async () => write.release());
  await waitFor(() => expect(server.writes).toHaveLength(2));
  expect(server.writes.map((row) => [row.prompt, row.workflowRevision])).toEqual([
    ["Build A.", 8],
    ["Build ABC.", 9],
  ]);
  await waitFor(() => expect(server.revision()).toBe(10));
  await waitFor(() => expect(screen.queryByText("Applying…")).not.toBeInTheDocument());
  expect(prompt()).toHaveValue("Build ABC.");
  expect(screen.queryByText(/Workflow changed elsewhere/)).not.toBeInTheDocument();

  view.unmount();
  render(<StateConfigurationPanel state={states[0]} onClose={vi.fn()} />);
  await waitFor(() => expect(prompt()).toHaveValue("Build ABC."));
});

it("[overhaul-881] a failed save keeps the edit and shows the error", async () => {
  const server = launchBindingServer();
  await installServer(server);
  await readWorkflowSettings(PROJECT, TYPE);
  render(<StateConfigurationPanel state={states[0]} onClose={vi.fn()} />);
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));

  server.failNextWrite("Launch prompt is too long for this provider.");
  leavePrompt("Build it, at length.");

  expect(await screen.findByText("Launch prompt is too long for this provider.")).toBeVisible();
  await waitFor(() => expect(screen.queryByText("Applying…")).not.toBeInTheDocument());
  expect(prompt()).toHaveValue("Build it, at length.");
  expect(server.bindings.build.prompt).toBe("Build it.");

  fireEvent.blur(prompt());
  await waitFor(() => expect(server.bindings.build.prompt).toBe("Build it, at length."));
  await waitFor(() => expect(
    screen.queryByText("Launch prompt is too long for this provider."),
  ).not.toBeInTheDocument());
});

it("[overhaul-888] a prompt reverted to its stored text while an autosave is in flight stays in the input and saves next", async () => {
  const server = launchBindingServer();
  await installServer(server);
  await readWorkflowSettings(PROJECT, TYPE);
  render(<StateConfigurationPanel state={states[0]} onClose={vi.fn()} />);
  await waitFor(() => expect(prompt()).toHaveValue("Build it."));

  const write = server.hold("write");
  leavePrompt("Build A.");
  await act(async () => write.started);
  typePrompt("Build it.");

  await act(async () => write.release());
  await waitFor(() => expect(server.revision()).toBe(9));
  await waitFor(() => expect(screen.queryByText("Applying…")).not.toBeInTheDocument());
  expect(server.bindings.build.prompt).toBe("Build A.");
  expect(prompt()).toHaveValue("Build it.");
  expect(server.writes).toHaveLength(1);

  fireEvent.blur(prompt());
  await waitFor(() => expect(server.bindings.build.prompt).toBe("Build it."));
  expect(server.writes.map((row) => [row.prompt, row.workflowRevision])).toEqual([
    ["Build A.", 8],
    ["Build it.", 9],
  ]);
  await waitFor(() => expect(screen.queryByText("Applying…")).not.toBeInTheDocument());
  expect(prompt()).toHaveValue("Build it.");
});
