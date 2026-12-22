import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import { LaunchDefaultPicker } from "../features/workflows/LaunchDefaultPicker";
import { useProviderCapabilitiesQuery } from "../features/workflows/providerQueries";
import { initializeStudioRuntime } from "../runtime";
import { createBrowserRuntime } from "../runtime/browserRuntime";
import { resetStudioApolloClient } from "../shared/apollo/client";
import { installModelRefreshServer } from "./modelRefreshServer";

// CDN-4069: Settings > Models refreshes the provider models without a restart.

/** A launch selector that was already on screen when Settings opened. */
function LaunchSelector() {
  const capabilities = useProviderCapabilitiesQuery().data ?? [];
  return (
    <section aria-label="Launch selector">
      <LaunchDefaultPicker
        providerCapabilities={capabilities}
        value={{ provider: "codex", profile: "", model: "", reasoning: "" }}
        onChange={() => {}}
      />
    </section>
  );
}

const optionsOf = (select: HTMLElement) =>
  within(select).getAllByRole("option").map((option) => option.textContent);

const launchModels = () => optionsOf(within(
  screen.getByRole("region", { name: "Launch selector" }),
).getByRole("combobox", { name: "Model" }));

async function openModels() {
  render(<><LaunchSelector /><SettingsModal /></>);
  const dialog = await screen.findByRole("dialog", { name: "Studio settings" });
  const model = await within(dialog).findByRole("combobox", { name: "Model" });
  return {
    dialog: within(dialog),
    model,
    refresh: within(dialog).getByRole("button", { name: /^Refresh/ }),
  };
}

/** Close everything and read the saved catalog again from the backend. */
async function reopenCold() {
  cleanup();
  await resetStudioApolloClient();
  return openModels();
}

describe("overhaul acceptance — refresh provider models from Settings", () => {
  beforeEach(() => {
    useModalStore.setState({
      modalStack: [{ type: "settings" }],
      presentedNoticeIds: new Set(),
    });
  });

  afterEach(() => {
    initializeStudioRuntime(createBrowserRuntime({ environment: {} }));
  });

  it("[overhaul-951] refreshes once at a time and offers the new models everywhere without a restart", async () => {
    const server = installModelRefreshServer();
    const { dialog, model, refresh } = await openModels();
    expect(refresh).toHaveTextContent("Refresh models");
    expect(optionsOf(model)).not.toContain("gpt-new");

    const release = server.holdRefresh();
    refresh.focus();
    fireEvent.click(refresh);
    expect(refresh).toHaveTextContent("Refreshing…");
    expect(refresh).toHaveAttribute("aria-disabled", "true");
    expect(refresh).toHaveFocus();
    expect(dialog.getByText("Refreshing models for claude and codex…")).toBeVisible();
    fireEvent.click(refresh);
    await waitFor(() => expect(server.count("RefreshProviderModels")).toBe(1));

    await act(async () => release());
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();
    expect(server.count("RefreshProviderModels")).toBe(1);
    expect(refresh).toHaveTextContent("Refresh models");
    expect(refresh).toHaveAttribute("aria-disabled", "false");
    expect(refresh).toBeEnabled();
    expect(optionsOf(model)).toEqual(["Provider default", "gpt-5.4", "gpt-new"]);
    expect(launchModels()).toEqual(["Provider default", "gpt-5.4", "gpt-new"]);

    fireEvent.click(refresh);
    await waitFor(() => expect(server.count("RefreshProviderModels")).toBe(2));
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();

    const reopened = await reopenCold();
    expect(optionsOf(reopened.model)).toEqual(["Provider default", "gpt-5.4", "gpt-new"]);
  });

  it("[overhaul-952] keeps an unsaved Settings draft through a refresh, then saves it", async () => {
    const server = installModelRefreshServer();
    const { dialog, model, refresh } = await openModels();
    fireEvent.click(dialog.getByRole("checkbox", { name: "Activate gemini" }));
    fireEvent.change(model, { target: { value: "gpt-old" } });
    expect(dialog.getByText("2 unsaved changes")).toBeInTheDocument();

    fireEvent.click(refresh);
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();
    // gemini is on in the draft only, so it was not asked.
    expect(dialog.queryByText(/gemini\. Saved/)).toBeNull();
    expect(dialog.getByRole("checkbox", { name: "Activate gemini" })).toBeChecked();
    expect(model).toHaveValue("gpt-old");
    expect(optionsOf(model)).toContain("gpt-old (unsupported)");
    expect(dialog.getByText("2 unsaved changes")).toBeInTheDocument();
    expect(server.count("UpdateProviderCatalog")).toBe(0);

    fireEvent.change(model, { target: { value: "gpt-new" } });
    fireEvent.click(dialog.getByRole("button", { name: "Save changes" }));
    expect(await dialog.findByText("No unsaved changes")).toBeInTheDocument();
    expect(server.saved.globalDefault.model).toBe("gpt-new");
    expect(server.saved.activated).toContain("gemini");
  });

  it("[overhaul-953] leaves activation, profiles and a default whose model is gone as they were saved", async () => {
    const server = installModelRefreshServer();
    server.live.codex = { models: ["gpt-new"], retained: ["gpt-old"] };
    const before = { ...server.saved, models: undefined };
    const { dialog, model, refresh } = await openModels();

    fireEvent.click(refresh);
    expect(await dialog.findByText(/codex no longer lists gpt-old/)).toBeVisible();
    expect(model).toHaveValue("gpt-5.4");
    expect(optionsOf(model)).toContain("gpt-5.4 (unsupported)");
    expect(await dialog.findByRole("alert")).toHaveTextContent(
      "Model 'gpt-5.4' is not compatible with agent/provider 'codex'.",
    );
    expect(dialog.getByText("No unsaved changes")).toBeInTheDocument();
    expect(server.count("UpdateProviderCatalog")).toBe(0);
    expect({ ...server.saved, models: undefined }).toEqual(before);

    const reopened = await reopenCold();
    expect(reopened.model).toHaveValue("gpt-5.4");
    expect(reopened.dialog.getByRole("checkbox", { name: "Activate claude" })).toBeChecked();
    expect(reopened.dialog.getByRole("checkbox", { name: "Activate gemini" })).not.toBeChecked();
    expect(reopened.dialog.getByRole("button", { name: "Remove Codex profile work" }))
      .toBeVisible();
  });

  it("[overhaul-954] applies the provider that answered and names the ones that did not", async () => {
    const server = installModelRefreshServer();
    server.saved.activated = ["claude", "codex", "gemini"];
    server.live.gemini = { failure: "The gemini command took too long to answer." };
    const { dialog, model, refresh } = await openModels();

    fireEvent.click(refresh);
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();
    expect(dialog.getByRole("alert")).toHaveTextContent(
      "gemini was not refreshed: The gemini command took too long to answer.",
    );
    expect(dialog.getByText(
      "No refresh available for claude. Saved models are unchanged.",
    )).toBeVisible();
    expect(optionsOf(model)).toContain("gpt-new");

    fireEvent.change(dialog.getByRole("combobox", { name: "Agent/provider" }), {
      target: { value: "gemini" },
    });
    expect(optionsOf(model)).toEqual(["Provider default", "gemini-pro"]);
  });

  it("[overhaul-955] keeps every model when no provider answers, and refreshes on a second try", async () => {
    const server = installModelRefreshServer();
    server.live = {
      claude: { failure: "The claude command is not installed or cannot run." },
      codex: { failure: "The codex command could not list its models. Check that it is signed in." },
    };
    const { dialog, model, refresh } = await openModels();

    fireEvent.click(refresh);
    await waitFor(() => expect(dialog.getAllByRole("alert")).toHaveLength(2));
    expect(dialog.getByText(/claude was not refreshed: .* not installed/)).toBeVisible();
    expect(dialog.getByText(/codex was not refreshed: .* signed in/)).toBeVisible();
    expect(dialog.queryByText(/Refreshed models/)).toBeNull();
    expect(optionsOf(model)).toEqual(["Provider default", "gpt-5.4", "gpt-old"]);
    expect(launchModels()).toEqual(["Provider default", "gpt-5.4", "gpt-old"]);

    server.live.codex = { models: ["gpt-5.4", "gpt-new"] };
    server.live.claude = { models: ["opus", "opus-next"] };
    fireEvent.click(refresh);
    expect(await dialog.findByText("Refreshed models for claude and codex.")).toBeVisible();
    expect(dialog.queryByRole("alert")).toBeNull();
    expect(optionsOf(model)).toContain("gpt-new");
  });

  it("[overhaul-956] reports a refresh request that fails outright and can be retried", async () => {
    const server = installModelRefreshServer();
    server.refusal = "database is locked";
    const { dialog, model, refresh } = await openModels();

    fireEvent.click(refresh);
    expect(await dialog.findByRole("alert")).toHaveTextContent(
      /Models were not refreshed: .*database is locked/,
    );
    expect(optionsOf(model)).toContain("gpt-old");
    expect(refresh).toHaveAttribute("aria-disabled", "false");

    server.refusal = null;
    fireEvent.click(refresh);
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();
    expect(dialog.queryByRole("alert")).toBeNull();
  });

  it("[overhaul-957] asks for a saved provider before it can refresh", async () => {
    const server = installModelRefreshServer();
    server.saved.activated = [];
    const { dialog, refresh } = await openModels();
    const hint = "Turn on a provider and save your changes to refresh its models.";
    expect(refresh).toBeDisabled();
    expect(dialog.getByText(hint)).toBeVisible();

    fireEvent.click(dialog.getByRole("checkbox", { name: "Activate codex" }));
    expect(refresh).toBeDisabled();
    fireEvent.click(dialog.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(refresh).toBeEnabled());
    expect(dialog.queryByText(hint)).toBeNull();
  });

  it("[overhaul-958] shows a refresh still running after Settings is reopened", async () => {
    const server = installModelRefreshServer();
    const first = await openModels();
    const release = server.holdRefresh();
    fireEvent.click(first.refresh);
    await waitFor(() => expect(server.count("RefreshProviderModels")).toBe(1));

    cleanup();
    const { dialog, model, refresh } = await openModels();
    expect(refresh).toHaveTextContent("Refreshing…");
    fireEvent.click(refresh);
    await act(async () => release());
    expect(await dialog.findByText("Refreshed models for codex.")).toBeVisible();
    expect(server.count("RefreshProviderModels")).toBe(1);
    expect(optionsOf(model)).toContain("gpt-new");
  });
});
