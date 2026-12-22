import { useEffect, useState } from "react";
import {
  declareMutation,
  executeDeclaredMutation,
} from "../../shared/apollo/declaredMutation";
import {
  LoadProviderCatalogDocument,
  RefreshProviderModelsDocument,
} from "../settings/generated/providerCatalog.documents";
import type {
  RefreshProviderModelsMutation,
} from "../settings/generated/providerCatalog.documents";
import { getProviderCapabilitiesSnapshot } from "./providerQueries";
import { useWorkflowEditorStore } from "./workflowEditorStore";

export type ProviderModelOutcome =
  RefreshProviderModelsMutation["refresh_provider_models"]["outcomes"][number];

const providerModelRefresh = declareMutation({
  document: RefreshProviderModelsDocument,
  variables: () => ({}),
  root: "refresh_provider_models",
  // Only the models are replaced, so activation, Codex profiles and the default
  // stay as the last save left them.
  membership: (cache, { catalog }) => {
    cache.updateQuery({ query: LoadProviderCatalogDocument }, (current) =>
      current && {
        provider_catalog: {
          ...current.provider_catalog,
          agent_models: catalog.agent_models,
          reasoning_levels: catalog.reasoning_levels,
        },
      });
  },
  committed: () => {
    useWorkflowEditorStore.setState({
      providerCapabilities: getProviderCapabilitiesSnapshot() ?? [],
    });
  },
  result: ({ outcomes }) => outcomes,
});

let running: Promise<ProviderModelOutcome[]> | null = null;

/** Ask the activated providers for their models. A second call joins the first. */
export function refreshProviderModels(): Promise<ProviderModelOutcome[]> {
  running ??= executeDeclaredMutation(providerModelRefresh, undefined).finally(() => {
    running = null;
  });
  return running;
}

export type ProviderModelRefreshState =
  | { kind: "idle" }
  | { kind: "refreshing" }
  | { kind: "settled"; outcomes: ProviderModelOutcome[] }
  | { kind: "failed"; error: unknown };

export function useProviderModelRefresh() {
  const [state, setState] = useState<ProviderModelRefreshState>(
    () => ({ kind: running ? "refreshing" : "idle" }),
  );

  const refresh = async () => {
    setState({ kind: "refreshing" });
    try {
      setState({ kind: "settled", outcomes: await refreshProviderModels() });
    } catch (error) {
      setState({ kind: "failed", error });
    }
  };

  // Settings can be closed and reopened while a refresh runs.
  useEffect(() => {
    if (running) void refresh();
  }, []);

  return { state, refresh };
}
