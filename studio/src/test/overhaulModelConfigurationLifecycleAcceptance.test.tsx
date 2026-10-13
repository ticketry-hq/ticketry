import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import { updateProviderCatalog } from "../features/workflows/providerQueries";
import { initializeStudioRuntime } from "../runtime";
import { createBrowserRuntime } from "../runtime/browserRuntime";
import { installDesktopGraphQlRuntime } from "./desktopGraphQlRuntime";

// CODING-2921: Model configuration reads its saved catalog from the Apollo
// provider catalog read and edits through the shared editor lifecycle in
// explicit-commit mode, driven by the Settings commit bar. Every case runs over
// the desktop GraphQL runtime transport stub; the stub below is the server.

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (error: unknown) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

interface StoredCatalog {
  activated: string[];
  codexProfiles: string[];
  model: string;
}

const providers = [
  { id: "p-claude", slug: "claude" },
  { id: "p-codex", slug: "codex" },
  { id: "p-gemini", slug: "gemini" },
];

const models = [
  ["m-sonnet", "p-claude", "sonnet"],
  ["m-luna", "p-codex", "gpt-5.6-luna"],
  ["m-astra", "p-codex", "gpt-6-astra"],
  ["m-sol", "p-codex", "gpt-6-sol"],
  ["m-gemini", "p-gemini", "gemini-pro"],
] as const;

function catalogPayload(stored: StoredCatalog) {
  const row = (provider: (typeof providers)[number]) => ({
    __typename: "WorktrackerProvider",
    ...provider,
    activated: stored.activated.includes(provider.slug),
    supports_unattended: true,
  });
  return {
    __typename: "ProviderCatalog",
    configurable_providers: providers.map(row),
    providers: providers
      .filter((provider) => stored.activated.includes(provider.slug))
      .map(row),
    agent_models: models.map(([id, provider, name], index) => ({
      __typename: "WorktrackerAgentmodel",
      id,
      provider,
      name,
      reasoning_levels: {
        __typename: "WorktrackerAgentmodelreasoninglevelConnection",
        nodes: [{
          __typename: "WorktrackerAgentmodelreasoninglevel",
          id: index + 1,
          reasoning_level_id: "r-high",
        }],
      },
    })),
    reasoning_levels: [{
      __typename: "WorktrackerReasoninglevel",
      id: "r-high",
      name: "high",
    }],
    codex_profiles: stored.codexProfiles,
    global_default: {
      __typename: "GlobalLaunchDefault",
      provider: "codex",
      profile: null,
      model: stored.model,
      reasoning: "high",
    },
  };
}

interface CatalogServer {
  stored: StoredCatalog;
  updates: Record<string, unknown>[];
  /** Answers the next update instead of applying it straight away. */
  holdNextUpdate: () => Deferred<void>;
  failNextUpdate: (reason: string) => void;
}

function installCatalogServer(): CatalogServer {
  let held: Deferred<void> | null = null;
  let failure: string | null = null;
  const server: CatalogServer = {
    stored: { activated: ["claude", "codex"], codexProfiles: [], model: "gpt-5.6-luna" },
    updates: [],
    holdNextUpdate: () => {
      held = deferred<void>();
      return held;
    },
    failNextUpdate: (reason) => {
      failure = reason;
    },
  };
  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "LoadProviderCatalog") {
      return { provider_catalog: catalogPayload(server.stored) } as never;
    }
    if (operation === "UpdateProviderCatalog") {
      const input = variables as unknown as Record<string, unknown>;
      server.updates.push(input);
      const gate = held;
      held = null;
      if (gate) await gate.promise;
      if (failure) {
        const reason = failure;
        failure = null;
        throw new Error(reason);
      }
      server.stored = {
        activated: input.activatedProviders as string[],
        codexProfiles: input.codexProfiles as string[],
        model: input.defaultModel as string,
      };
      return { update_provider_catalog: catalogPayload(server.stored) } as never;
    }
    return {} as never;
  });
  return server;
}

async function openModels() {
  render(<SettingsModal />);
  const dialog = await screen.findByRole("dialog", { name: "Studio settings" });
  const model = await within(dialog).findByRole("combobox", { name: "Model" });
  return {
    dialog,
    model,
    commitBar: within(dialog).getByRole("region", {
      name: "Settings commit actions",
    }),
    applied: within(dialog).getByRole("log", { name: "Applied changes" }),
    save: within(dialog).getByRole("button", { name: "Save changes" }),
    discard: within(dialog).getByRole("button", { name: "Discard" }),
  };
}

describe("overhaul acceptance — Model configuration editor lifecycle", () => {
  beforeEach(() => {
    useModalStore.setState({
      modalStack: [{ type: "settings" }],
      presentedNoticeIds: new Set(),
    });
  });

  afterEach(() => {
    initializeStudioRuntime(createBrowserRuntime({ environment: {} }));
  });

  it("[overhaul-882] keeps a picker edit made during an in-flight save pending afterwards", async () => {
    const server = installCatalogServer();
    const { dialog, model, commitBar, applied, save } = await openModels();

    fireEvent.change(model, { target: { value: "gpt-6-astra" } });
    expect(within(commitBar).getByText("1 unsaved change")).toBeInTheDocument();

    const response = server.holdNextUpdate();
    fireEvent.click(save);
    expect(
      await within(commitBar).findByRole("button", { name: "Saving…" }),
    ).toBeDisabled();
    expect(server.updates).toHaveLength(1);
    expect(server.updates[0]).toMatchObject({ defaultModel: "gpt-6-astra" });

    fireEvent.change(model, { target: { value: "gpt-6-sol" } });
    await act(async () => {
      response.resolve();
    });

    expect(
      await within(dialog).findByText("Model configuration saved."),
    ).toBeInTheDocument();
    expect(model).toHaveValue("gpt-6-sol");
    expect(within(commitBar).getByText("1 unsaved change")).toBeInTheDocument();
    expect(
      within(applied).getByText(
        "launch model changed from gpt-5.6-luna to gpt-6-astra",
      ),
    ).toBeInTheDocument();
    expect(
      within(applied).getByText(
        "launch model changed from gpt-6-astra to gpt-6-sol",
      ),
    ).toBeInTheDocument();
    expect(
      within(commitBar).getByRole("button", { name: "Save changes" }),
    ).toBeEnabled();
  });

  it("[overhaul-887] keeps a revert to the previous model made during an in-flight save pending, then saves it", async () => {
    const server = installCatalogServer();
    const { dialog, model, commitBar, save } = await openModels();

    fireEvent.change(model, { target: { value: "gpt-6-astra" } });
    const response = server.holdNextUpdate();
    fireEvent.click(save);
    expect(
      await within(commitBar).findByRole("button", { name: "Saving…" }),
    ).toBeDisabled();
    expect(server.updates[0]).toMatchObject({ defaultModel: "gpt-6-astra" });

    fireEvent.change(model, { target: { value: "gpt-5.6-luna" } });
    await act(async () => {
      response.resolve();
    });

    expect(
      await within(dialog).findByText("Model configuration saved."),
    ).toBeInTheDocument();
    expect(server.stored.model).toBe("gpt-6-astra");
    expect(model).toHaveValue("gpt-5.6-luna");
    expect(within(commitBar).getByText("1 unsaved change")).toBeInTheDocument();
    const saveAgain = within(commitBar).getByRole("button", { name: "Save changes" });
    expect(saveAgain).toBeEnabled();

    fireEvent.click(saveAgain);
    expect(
      await within(commitBar).findByText("No unsaved changes"),
    ).toBeInTheDocument();
    expect(server.updates).toHaveLength(2);
    expect(server.updates[1]).toMatchObject({ defaultModel: "gpt-5.6-luna" });
    expect(server.stored.model).toBe("gpt-5.6-luna");
    expect(model).toHaveValue("gpt-5.6-luna");
  });

  it("[overhaul-890] replaces obsolete save feedback with the default-provider deactivation guidance", async () => {
    const server = installCatalogServer();
    const { dialog, model, save } = await openModels();
    fireEvent.change(model, { target: { value: "gpt-6-astra" } });
    server.failNextUpdate("Earlier save failed");
    fireEvent.click(save);
    await within(dialog).findByText("Earlier save failed");
    fireEvent.click(within(dialog).getByRole("checkbox", { name: "Activate codex" }));
    expect(await within(dialog).findByText(/Repoint the launch default before deactivating/)).toBeVisible();
    expect(within(dialog).getByRole("checkbox", { name: "Activate codex" })).toBeChecked();
    expect(within(dialog).queryByText("Earlier save failed")).toBeNull();
  });

  it("[overhaul-883] discards back to the catalog Apollo holds", async () => {
    const server = installCatalogServer();
    const { dialog, model, commitBar, discard } = await openModels();

    fireEvent.click(within(dialog).getByRole("checkbox", { name: "Activate gemini" }));
    fireEvent.change(model, { target: { value: "gpt-6-astra" } });
    expect(within(commitBar).getByText("2 unsaved changes")).toBeInTheDocument();

    fireEvent.click(discard);

    expect(model).toHaveValue("gpt-5.6-luna");
    expect(
      within(dialog).getByRole("checkbox", { name: "Activate gemini" }),
    ).not.toBeChecked();
    expect(within(commitBar).getByText("No unsaved changes")).toBeInTheDocument();
    expect(server.updates).toHaveLength(0);
  });

  it("[overhaul-884] keeps the draft, the count and the server's reason when a save fails", async () => {
    const server = installCatalogServer();
    const { dialog, model, commitBar, save } = await openModels();

    fireEvent.change(model, { target: { value: "gpt-6-astra" } });
    fireEvent.click(within(dialog).getByRole("checkbox", { name: "Activate gemini" }));
    server.failNextUpdate("reasoning is not valid for provider 'codex'");
    fireEvent.click(save);

    expect(
      await within(dialog).findByText("reasoning is not valid for provider 'codex'"),
    ).toBeInTheDocument();
    expect(model).toHaveValue("gpt-6-astra");
    expect(
      within(dialog).getByRole("checkbox", { name: "Activate gemini" }),
    ).toBeChecked();
    expect(within(commitBar).getByText("2 unsaved changes")).toBeInTheDocument();
    expect(
      within(commitBar).getByRole("button", { name: "Save changes" }),
    ).toBeEnabled();
    expect(server.stored.model).toBe("gpt-5.6-luna");
  });

  it("[overhaul-885] keeps the Models draft while other Settings sections are shown", async () => {
    installCatalogServer();
    const { dialog, model, commitBar } = await openModels();

    fireEvent.change(model, { target: { value: "gpt-6-sol" } });
    fireEvent.click(within(dialog).getByRole("tab", { name: "Keyboard shortcuts" }));
    expect(
      within(dialog).getByRole("tab", { name: "Keyboard shortcuts" }),
    ).toHaveAttribute("aria-selected", "true");
    fireEvent.click(within(dialog).getByRole("tab", { name: "Models" }));

    expect(within(dialog).getByRole("combobox", { name: "Model" })).toHaveValue(
      "gpt-6-sol",
    );
    expect(within(commitBar).getByText("1 unsaved change")).toBeInTheDocument();
  });

  it("[overhaul-886] follows a catalog change from another surface only while clean", async () => {
    const server = installCatalogServer();
    const { model, commitBar } = await openModels();
    const otherSurfaceSaves = (catalogModel: string) =>
      act(async () => {
        await updateProviderCatalog({
          activated_providers: ["claude", "codex"],
          codex_profiles: [],
          global_default: {
            provider: "codex",
            profile: null,
            model: catalogModel,
            reasoning: "high",
          },
        });
      });

    await otherSurfaceSaves("gpt-6-astra");
    expect(model).toHaveValue("gpt-6-astra");
    expect(within(commitBar).getByText("No unsaved changes")).toBeInTheDocument();

    fireEvent.change(model, { target: { value: "gpt-6-sol" } });
    await otherSurfaceSaves("gpt-5.6-luna");

    expect(server.stored.model).toBe("gpt-5.6-luna");
    expect(model).toHaveValue("gpt-6-sol");
    expect(within(commitBar).getByText("1 unsaved change")).toBeInTheDocument();
  });
});
