import { documentOperationName } from "../graphql-foundation/typedDocument";
import { installDesktopGraphQlRuntime } from "./desktopGraphQlRuntime";

// The Rust side of a model refresh: a saved catalog, what each provider would
// answer now, and the same per-provider rules (a failed or persisted-only
// provider keeps its rows).

interface GlobalDefault {
  provider: string;
  profile: string | null;
  model: string;
  reasoning: string;
}

export interface SavedCatalog {
  activated: string[];
  codexProfiles: string[];
  globalDefault: GlobalDefault;
  models: Record<string, string[]>;
}

/** New models, no live list, or the reason the provider could not be read. */
type LiveAnswer =
  | { models: string[]; retained?: string[] }
  | "unavailable"
  | { failure: string };

const SLUGS = ["claude", "codex", "gemini"];

function modelRows(saved: SavedCatalog) {
  let relation = 0;
  return SLUGS.flatMap((slug) => (saved.models[slug] ?? []).map((name) => ({
    __typename: "WorktrackerAgentmodel",
    id: `${slug}:${name}`,
    provider: `p-${slug}`,
    name,
    reasoning_levels: {
      __typename: "WorktrackerAgentmodelreasoninglevelConnection",
      nodes: [{
        __typename: "WorktrackerAgentmodelreasoninglevel",
        id: ++relation,
        reasoning_level_id: "r-high",
      }],
    },
  })));
}

const reasoningRows = () => [
  { __typename: "WorktrackerReasoninglevel", id: "r-high", name: "high" },
];

function catalogPayload(saved: SavedCatalog) {
  const rows = SLUGS.map((slug) => ({
    __typename: "WorktrackerProvider",
    id: `p-${slug}`,
    slug,
    activated: saved.activated.includes(slug),
    supports_unattended: true,
  }));
  return {
    __typename: "ProviderCatalog",
    configurable_providers: rows,
    providers: rows.filter((row) => row.activated),
    agent_models: modelRows(saved),
    reasoning_levels: reasoningRows(),
    codex_profiles: saved.codexProfiles,
    global_default: { __typename: "GlobalLaunchDefault", ...saved.globalDefault },
  };
}

export function installModelRefreshServer() {
  let gate: Promise<void> | null = null;
  const server = {
    saved: {
      activated: ["claude", "codex"],
      codexProfiles: ["work"],
      globalDefault: { provider: "codex", profile: null, model: "gpt-5.4", reasoning: "high" },
      models: { claude: ["opus"], codex: ["gpt-5.4", "gpt-old"], gemini: ["gemini-pro"] },
    } as SavedCatalog,
    live: { claude: "unavailable", codex: { models: ["gpt-5.4", "gpt-new"] } } as
      Record<string, LiveAnswer>,
    /** Set to refuse the whole request, as an unreachable backend does. */
    refusal: null as string | null,
    operations: [] as string[],
    count: (operation: string) =>
      server.operations.filter((name) => name === operation).length,
    /** Keep refreshes unanswered until the returned function is called. */
    holdRefresh: () => {
      let release!: () => void;
      gate = new Promise((resolve) => {
        release = resolve;
      });
      return () => {
        gate = null;
        release();
      };
    },
  };

  const refresh = async () => {
    if (gate) await gate;
    if (server.refusal) throw new Error(server.refusal);
    const outcomes = server.saved.activated.map((provider) => {
      const answer = server.live[provider] ?? "unavailable";
      const outcome = (status: string, detail: string | null, retained: string[]) => ({
        __typename: "ProviderModelRefresh", provider, status, detail, retained_models: retained,
      });
      if (answer === "unavailable") return outcome("unavailable", null, []);
      if ("failure" in answer) return outcome("failed", answer.failure, []);
      const retained = answer.retained ?? [];
      server.saved = {
        ...server.saved,
        models: { ...server.saved.models, [provider]: [...answer.models, ...retained] },
      };
      return outcome("refreshed", null, retained);
    });
    return {
      refresh_provider_models: {
        __typename: "ProviderModelsRefresh",
        outcomes,
        catalog: {
          __typename: "ProviderCatalog",
          agent_models: modelRows(server.saved),
          reasoning_levels: reasoningRows(),
        },
      },
    };
  };

  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    server.operations.push(operation);
    if (operation === "LoadProviderCatalog") {
      return { provider_catalog: catalogPayload(server.saved) } as never;
    }
    if (operation === "RefreshProviderModels") return await refresh() as never;
    if (operation === "UpdateProviderCatalog") {
      const input = variables as unknown as Record<string, unknown>;
      server.saved = {
        ...server.saved,
        activated: input.activatedProviders as string[],
        codexProfiles: input.codexProfiles as string[],
        globalDefault: {
          provider: input.defaultProvider as string,
          profile: input.defaultProfile as string | null,
          model: input.defaultModel as string,
          reasoning: input.defaultReasoning as string,
        },
      };
      return { update_provider_catalog: catalogPayload(server.saved) } as never;
    }
    return {} as never;
  });
  return server;
}
