import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ModalHost } from "../app/modal/ModalHost";
import { useModalStore } from "../app/modal/modalStore";
import { useGlobalKeymap } from "../app/navigation/useGlobalKeymap";
import { studioKeymapRegistry } from "../app/navigation/keymapRegistry";
import { StudioFooter } from "../app/shell/StudioFooter";
import { useStudioStore } from "../features/projects/store";
import { KeyboardSettingsPanel } from "../features/studio/modals/KeyboardSettingsPanel";
import { useWorkflowEditorStore } from "../features/workflows/workflowEditorStore";

const settingsApi = vi.hoisted(() => ({
  getIssueTypes: vi.fn(),
  getStates: vi.fn(),
  getProjectWorkItems: vi.fn(),
  getLaunchProviderCapabilities: vi.fn(),
  getIssueTypeWorkflowSettings: vi.fn(),
  getProviderCatalog: vi.fn(),
  putProviderCatalog: vi.fn(),
}));

const keybindingApi = vi.hoisted(() => ({
  saveKeybindingOverrides: vi.fn(),
}));

vi.mock("../app/navigation/keymapSettings", () => keybindingApi);

vi.mock("./legacyApiFixture", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./legacyApiFixture")>()),
  ...settingsApi,
}));

vi.mock("../features/workflows/providerQueries", async () => {
  const { providerCatalogHoldingStub } = await import("./providerCatalogHoldingStub");
  const queries = {
    setProviderCapabilities: vi.fn(),
    loadProviderCapabilities: settingsApi.getLaunchProviderCapabilities,
    loadConfigurableProviderCapabilities: async () => providerCapabilities,
    getProviderCapabilitiesSnapshot: () => providerCapabilities,
    loadProviderCatalog: async () => (await settingsApi.getProviderCatalog()).value,
    updateProviderCatalog: async (value: unknown) =>
      (await settingsApi.putProviderCatalog(value)).value,
    useProviderCatalogQuery: () => ({ data: savedCatalog, isLoading: false, isError: false }),
    useProviderCapabilitiesQuery: () => ({ data: providerCapabilities, isLoading: false, isError: false }),
  };
  return { ...queries, ...providerCatalogHoldingStub(queries as never) };
});

const savedCatalog = {
  activated_providers: ["claude", "codex"] as const,
  global_default: {
    provider: "claude" as const,
    model: "sonnet",
    reasoning: "high",
  },
};

const providerCapabilities = [
  {
    agent: "claude",
    accepts_model: true,
    accepts_any_model: false,
    model_aliases: ["sonnet", "opus", "haiku"],
    model_prefixes: ["claude-"],
    reasoning_levels: ["low", "medium", "high"],
  },
  {
    agent: "codex",
    accepts_model: true,
    accepts_any_model: false,
    model_aliases: ["gpt-5.6-luna"],
    model_prefixes: ["gpt-"],
    reasoning_levels: ["low", "medium", "high"],
  },
];

function renderAndOpenSettings() {
  render(
    <>
      <StudioFooter />
      <ModalHost />
    </>,
  );

  const opener = screen.getByRole("button", { name: "Open Settings" });
  opener.focus();
  fireEvent.click(opener);
  return opener;
}

function GlobalKeymapHarness() {
  useGlobalKeymap();
  return null;
}

describe("overhaul acceptance — settings", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    studioKeymapRegistry.setOverrides([]);
    keybindingApi.saveKeybindingOverrides.mockImplementation(async (overrides) => {
      studioKeymapRegistry.setOverrides(overrides);
    });
    useModalStore.setState({
      modalStack: [],
      presentedNoticeIds: new Set(),
    });
    useStudioStore.setState({ selectedProjectId: "project-1" });
    useWorkflowEditorStore.setState(
      useWorkflowEditorStore.getInitialState(),
      true,
    );
    settingsApi.getLaunchProviderCapabilities.mockResolvedValue(
      providerCapabilities,
    );
    settingsApi.getProviderCatalog.mockResolvedValue({ value: savedCatalog });
    settingsApi.putProviderCatalog.mockImplementation(async (value) => ({
      value,
    }));
  });

  it("[overhaul-22] cold-opens Settings onto Models without loading workflow catalogs", async () => {
    renderAndOpenSettings();

    const dialog = await screen.findByRole("dialog", {
      name: "Studio settings",
    });
    expect(
      await within(dialog).findByRole("heading", { name: "Models" }),
    ).toBeInTheDocument();
    expect(
      await within(dialog).findByRole("region", {
        name: "Model configuration",
      }),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Agent/provider" }))
      .toHaveValue("claude");
    expect(within(dialog).getByLabelText("Model"))
      .toHaveValue("sonnet");
    expect(within(dialog).getByRole("combobox", { name: "Reasoning" }))
      .toHaveValue("high");
    expect(within(dialog).getByText("No unsaved changes")).toBeInTheDocument();

    expect(within(dialog).queryByRole("group", { name: "Workflow" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByRole("tab", { name: "States" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByRole("tab", { name: "Issue types" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByRole("region", { name: "State catalog" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Add state" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: "State name" }))
      .not.toBeInTheDocument();
    expect(within(dialog).queryByLabelText("State name for Todo"))
      .not.toBeInTheDocument();

    expect(settingsApi.getProviderCatalog).toHaveBeenCalledOnce();
    expect(settingsApi.getLaunchProviderCapabilities).toHaveBeenCalledOnce();
    expect(settingsApi.getIssueTypes).not.toHaveBeenCalled();
    expect(settingsApi.getStates).not.toHaveBeenCalled();
    expect(settingsApi.getProjectWorkItems).not.toHaveBeenCalled();
    expect(settingsApi.getIssueTypeWorkflowSettings).not.toHaveBeenCalled();
  });

  it("[overhaul-122] edits and persists keyboard shortcuts inside Settings", async () => {
    render(
      <>
        <GlobalKeymapHarness />
        <StudioFooter />
        <ModalHost />
      </>,
    );

    expect(
      screen.queryByRole("button", { name: "Open Keyboard Shortcuts" }),
    ).not.toBeInTheDocument();

    fireEvent.keyDown(document, { key: "?" });

    const dialog = await screen.findByRole("dialog", {
      name: "Studio settings",
    });

    expect(
      within(dialog).getByRole("heading", { name: "Keyboard shortcuts" }),
    ).toBeInTheDocument();
    const runNow = within(dialog).getByRole("button", {
      name: "Run now without planning, current shortcut R, change binding",
    });
    fireEvent.click(runNow);
    expect(runNow).toHaveTextContent("Press a chord…");
    expect(runNow).toHaveAccessibleName(
      "Run now without planning, current shortcut R, recording, press a new shortcut",
    );
    fireEvent.keyDown(window, { key: "x" });

    await waitFor(() => {
      expect(keybindingApi.saveKeybindingOverrides).toHaveBeenCalledWith([{
        context: "global",
        actionId: "run-now",
        chord: {
          key: "x",
          alt: false,
          control: false,
          meta: false,
          shift: false,
        },
      }]);
    });
    expect(runNow).toHaveTextContent("X");
    expect(runNow).toHaveAccessibleName(
      "Run now without planning, current shortcut X, change binding",
    );

    fireEvent.click(within(dialog).getByRole("button", {
      name: "Reset Run now without planning binding",
    }));
    await waitFor(() => {
      expect(keybindingApi.saveKeybindingOverrides).toHaveBeenLastCalledWith([]);
    });
    expect(runNow).toHaveTextContent("R");
    expect(runNow).toHaveAccessibleName(
      "Run now without planning, current shortcut R, change binding",
    );

    fireEvent.click(within(dialog).getByRole("tab", { name: "Models" }));
    expect(
      within(dialog).getByRole("heading", { name: "Models" }),
    ).toBeInTheDocument();

    fireEvent.click(
      within(dialog).getByRole("tab", { name: "Keyboard shortcuts" }),
    );
    expect(
      within(dialog).getByRole("heading", { name: "Keyboard shortcuts" }),
    ).toBeInTheDocument();
  });

  it("[overhaul-368] names keyboard binding controls with their current shortcut and recording state", () => {
    const searchBinding = {
      context: "global" as const,
      actionId: "search",
      chord: {
        key: "/",
        alt: false,
        control: false,
        meta: false,
        shift: false,
      },
    };
    const props = {
      overridden: new Set<string>(),
      recordingKey: null,
      message: null,
      saving: false,
      onRecord: vi.fn(),
      onReset: vi.fn(),
      onRestoreDefaults: vi.fn(),
    };
    const { rerender } = render(
      <KeyboardSettingsPanel bindings={[searchBinding]} {...props} />,
    );

    expect(screen.getByRole("button", {
      name: "Search, current shortcut Slash, change binding",
    })).toBeInTheDocument();

    const customizedBinding = {
      ...searchBinding,
      chord: { ...searchBinding.chord, key: "x" },
    };
    rerender(
      <KeyboardSettingsPanel
        bindings={[customizedBinding]}
        {...props}
        overridden={new Set(["global:search"])}
      />,
    );
    expect(screen.getByRole("button", {
      name: "Search, current shortcut X, change binding",
    })).toBeInTheDocument();

    rerender(
      <KeyboardSettingsPanel
        bindings={[customizedBinding]}
        {...props}
        recordingKey="global:search"
      />,
    );
    expect(screen.getByRole("button", {
      name: "Search, current shortcut X, recording, press a new shortcut",
    })).toBeInTheDocument();

    rerender(
      <KeyboardSettingsPanel
        bindings={[{ ...searchBinding, chord: null }]}
        {...props}
      />,
    );
    expect(screen.getByRole("button", {
      name: "Search, no shortcut assigned, set binding",
    })).toBeInTheDocument();
  });

  it("keeps validation, discard, save, failure, and model-only status behavior", async () => {
    renderAndOpenSettings();

    const dialog = await screen.findByRole("dialog", {
      name: "Studio settings",
    });
    const model = await within(dialog).findByLabelText("Model");
    const reasoning = within(dialog).getByRole("combobox", {
      name: "Reasoning",
    });
    const discard = within(dialog).getByRole("button", { name: "Discard" });
    const save = within(dialog).getByRole("button", { name: "Save changes" });

    // The model is a dropdown of catalog models, so an incompatible model
    // cannot be entered; only catalog aliases are offered.
    expect(
      within(model).queryByRole("option", { name: "not-a-claude-model" }),
    ).toBeNull();
    fireEvent.change(model, { target: { value: "opus" } });
    expect(within(dialog).getByText("1 unsaved change")).toBeInTheDocument();
    expect(discard).toBeEnabled();
    expect(save).toBeEnabled();

    fireEvent.click(discard);
    await waitFor(() => expect(model).toHaveValue("sonnet"));
    expect(reasoning).toHaveValue("high");
    expect(within(dialog).getByText("No unsaved changes")).toBeInTheDocument();
    expect(settingsApi.putProviderCatalog).not.toHaveBeenCalled();

    fireEvent.change(model, { target: { value: "opus" } });
    fireEvent.change(reasoning, { target: { value: "medium" } });
    expect(within(dialog).getByText("2 unsaved changes")).toBeInTheDocument();
    fireEvent.click(save);

    await waitFor(() => {
      expect(settingsApi.putProviderCatalog).toHaveBeenCalledWith({
        activated_providers: ["claude", "codex"],
        codex_profiles: [],
        global_default: {
          provider: "claude",
          profile: null,
          model: "opus",
          reasoning: "medium",
        },
      });
    });
    expect(
      await within(dialog).findByText("Model configuration saved."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("No unsaved changes")).toBeInTheDocument();
    const applied = within(dialog).getByRole("log", { name: "Applied changes" });
    expect(within(applied).getAllByText("Models")).toHaveLength(2);
    expect(within(applied).queryByText("Workflow")).not.toBeInTheDocument();

    settingsApi.putProviderCatalog.mockRejectedValueOnce(
      new Error("Provider catalog save failed."),
    );
    fireEvent.change(model, { target: { value: "haiku" } });
    fireEvent.click(save);

    expect(
      await within(dialog).findByText("Provider catalog save failed."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("1 unsaved change")).toBeInTheDocument();
    expect(model).toHaveValue("haiku");
    expect(settingsApi.putProviderCatalog).toHaveBeenCalledTimes(2);
    expect(within(applied).getAllByText("Models")).toHaveLength(3);
    expect(within(applied).queryByText("Workflow")).not.toBeInTheDocument();
  });

  it("preserves close, Escape, focus restoration, and focus containment", async () => {
    const opener = renderAndOpenSettings();

    let dialog = await screen.findByRole("dialog", { name: "Studio settings" });
    await within(dialog).findByRole("region", { name: "Model configuration" });
    const close = within(dialog).getByRole("button", { name: "Close dialog" });
    const reasoning = within(dialog).getByRole("combobox", {
      name: "Reasoning",
    });

    expect(close).toHaveFocus();
    reasoning.focus();
    fireEvent.keyDown(reasoning, { key: "Tab" });
    expect(close).toHaveFocus();
    fireEvent.keyDown(close, { key: "Tab", shiftKey: true });
    expect(reasoning).toHaveFocus();

    fireEvent.click(close);
    expect(screen.queryByRole("dialog", { name: "Studio settings" }))
      .not.toBeInTheDocument();
    expect(opener).toHaveFocus();

    fireEvent.click(opener);
    dialog = await screen.findByRole("dialog", { name: "Studio settings" });
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "Studio settings" }))
      .not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });
});
