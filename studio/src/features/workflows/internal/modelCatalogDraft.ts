import type { LaunchDefaultPickerValue } from "../LaunchDefaultPicker";
import { CONFIGURABLE_PROVIDERS } from "../launchBindingValidation";
import type {
  ConfigurableProvider,
  ProviderCatalog,
} from "../../../shared/api/types";

export const EMPTY_LAUNCH_DEFAULT: LaunchDefaultPickerValue = {
  provider: "",
  profile: "",
  model: "",
  reasoning: "",
};

export function launchDefaultFromCatalog(
  catalog: ProviderCatalog,
): LaunchDefaultPickerValue {
  const globalDefault = catalog.global_default;
  if (!globalDefault) return EMPTY_LAUNCH_DEFAULT;
  return {
    provider: globalDefault.provider,
    profile: globalDefault.profile ?? "",
    model: globalDefault.model ?? "",
    reasoning: globalDefault.reasoning ?? "",
  };
}

export function catalogFromDraft(
  activated: ConfigurableProvider[],
  launchDefault: LaunchDefaultPickerValue,
  codexProfiles: string[],
): ProviderCatalog {
  const provider = launchDefault.provider.trim();
  return {
    activated_providers: CONFIGURABLE_PROVIDERS.filter((candidate) =>
      activated.includes(candidate)),
    codex_profiles: codexProfiles,
    global_default: provider
      ? {
          provider: provider as ConfigurableProvider,
          profile: launchDefault.profile.trim() || null,
          model: launchDefault.model.trim() || null,
          reasoning: launchDefault.reasoning.trim() || null,
        }
      : null,
  };
}

/**
 * The one editable Model configuration value. The new-profile text box is
 * plain local input and stays outside it.
 */
export interface ModelCatalogDraft {
  activated: ConfigurableProvider[];
  codexProfiles: string[];
  launchDefault: LaunchDefaultPickerValue;
}

export const EMPTY_MODEL_CATALOG_DRAFT: ModelCatalogDraft = {
  activated: [],
  codexProfiles: [],
  launchDefault: EMPTY_LAUNCH_DEFAULT,
};

export function draftFromCatalog(catalog: ProviderCatalog): ModelCatalogDraft {
  return {
    activated: catalog.activated_providers,
    codexProfiles: catalog.codex_profiles ?? [],
    launchDefault: launchDefaultFromCatalog(catalog),
  };
}

export function catalogFromModelDraft(draft: ModelCatalogDraft): ProviderCatalog {
  return catalogFromDraft(draft.activated, draft.launchDefault, draft.codexProfiles);
}

/** Drafts are equal when they would save the same catalog. */
export function sameModelCatalogDraft(
  a: ModelCatalogDraft,
  b: ModelCatalogDraft,
): boolean {
  return countOutstandingCatalogChanges(
    catalogFromModelDraft(a),
    catalogFromModelDraft(b),
  ) === 0;
}

export function countOutstandingCatalogChanges(
  saved: ProviderCatalog | null,
  draft: ProviderCatalog,
): number {
  if (!saved) return 0;
  const providerChanges = CONFIGURABLE_PROVIDERS.filter(
    (provider) =>
      saved.activated_providers.includes(provider) !==
      draft.activated_providers.includes(provider),
  ).length;
  return providerChanges +
    Number((saved.codex_profiles ?? []).join("\0") !== draft.codex_profiles.join("\0")) +
    Number(
      (saved.global_default?.provider ?? null) !==
      (draft.global_default?.provider ?? null),
    ) +
    Number(
      (saved.global_default?.model ?? null) !==
      (draft.global_default?.model ?? null),
    ) +
    Number(
      (saved.global_default?.profile ?? null) !==
      (draft.global_default?.profile ?? null),
    ) +
    Number(
      (saved.global_default?.reasoning ?? null) !==
      (draft.global_default?.reasoning ?? null),
    );
}
