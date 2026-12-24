import type {
  LaunchAccountOption,
  LaunchChoice,
  LaunchModelOption,
} from "../../runtime/launchOptions";
import type { ProviderCapabilities } from "../../shared/api/types";
import type { BoardRunDestination } from "../board-sharing/boardRunDestinations";
import { effortDisplayName, modelDisplayName, providerDisplayName } from "./modelNames";

/**
 * How far one Mac's list can be trusted. `known` came from its own T3 Code;
 * `catalogue` is Ticketry's list standing in for it; `unknown` means this
 * build cannot ask. Only a `known` list proves a model is missing.
 */
export type StartModels = "known" | "catalogue" | "loading" | "unknown";

/** One Mac a run can be sent to. */
export interface StartMac {
  /** Null only for a Mac that shares no Board. */
  readonly macId: string | null;
  readonly name: string;
  /** Where a run is sent on the Board; absent for this Mac. */
  readonly destination?: BoardRunDestination;
  readonly isLocal: boolean;
  readonly models: StartModels;
  readonly accounts: readonly LaunchAccountOption[];
  /** Why no run can be sent there now; null when one can. */
  readonly blocked: { readonly reason: string; readonly waiting: boolean } | null;
}

/** The stage's own configuration, or the global default behind it. */
export interface DefaultLaunch {
  readonly provider: string;
  readonly model: string | null;
  readonly reasoning: string | null;
}

export type WantedLaunch = LaunchChoice | DefaultLaunch;

export interface FoundModel {
  readonly account: LaunchAccountOption;
  readonly model: LaunchModelOption;
}

export const accountUsable = (account: LaunchAccountOption) => account.enabled && account.signedIn;

const sameText = (left: string, right: string) => left.toLowerCase() === right.toLowerCase();

export function findModel(
  account: LaunchAccountOption, model: string | null,
): LaunchModelOption | undefined {
  return model === null
    ? account.models.find((option) => option.isDefault) ?? account.models[0]
    : account.models.find((option) => sameText(option.slug, model) || option.aliases.some((alias) => sameText(alias, model)));
}

/**
 * The account and model on one Mac. An account is matched by its id, else by
 * its name; one that is named but missing or switched off matches nothing, so
 * another account never stands in for it.
 */
export function findChoice(
  accounts: readonly LaunchAccountOption[], choice: WantedLaunch,
): FoundModel | null {
  const ofProvider = accounts.filter((account) => account.provider === choice.provider);
  const wanted = "account" in choice ? choice.account : undefined;
  const known = wanted?.id ? ofProvider.find((account) => account.id === wanted.id) : undefined;
  const candidates = known ? [known]
    : wanted ? ofProvider.filter((account) => sameText(account.name, wanted.name))
    : ofProvider;
  for (const account of candidates.filter(accountUsable)) {
    const model = findModel(account, choice.model);
    if (model) return { account, model };
  }
  return null;
}

/** The effort to run at: the wanted one where the model has it. */
export function supportedEffort(model: LaunchModelOption, wanted: string | null | undefined): string | null {
  const has = (id: string | null | undefined) => model.efforts.some((effort) => effort.id === id);
  if (wanted && has(wanted)) return wanted;
  if (has("high")) return "high";
  return model.efforts[0]?.id ?? null;
}

/** An account Ticketry's own catalogue stands in for has no id T3 Code knows. */
export const CATALOGUE_ACCOUNT = "";

export function choiceOf({ account, model }: FoundModel, effort: string | null): LaunchChoice {
  return {
    provider: account.provider,
    ...(account.id === CATALOGUE_ACCOUNT ? {} : { account: { id: account.id, name: account.name } }),
    model: model.slug,
    ...(effort ? { reasoning: effort } : {}),
  };
}

/** "Opus 5.5 · Team", as the model button, menus and messages say it. */
export function modelTitle(found: FoundModel): string {
  return found.account.id === CATALOGUE_ACCOUNT ? found.model.name : `${found.model.name} · ${found.account.name}`;
}

/** The same words for a choice this Mac does not have. */
export function missingModelTitle(
  choice: WantedLaunch, macs: readonly StartMac[],
): string {
  for (const mac of macs) {
    const found = findChoice(mac.accounts, choice);
    if (found) return modelTitle(found);
  }
  const model = choice.model ? modelDisplayName(choice.model) : providerDisplayName(choice.provider);
  const account = "account" in choice ? choice.account?.name : undefined;
  return account ? `${model} · ${account}` : model;
}

/** The same model through Antigravity, offered when Claude has it nowhere here. */
export function throughAntigravity(
  accounts: readonly LaunchAccountOption[], choice: WantedLaunch,
): FoundModel | null {
  if (choice.provider !== "claude" || !choice.model) return null;
  const slug = accounts.filter((account) => account.provider === "claude")
    .map((account) => findModel(account, choice.model)?.slug).find(Boolean) ?? choice.model;
  return findChoice(accounts, { provider: "agy", model: slug, reasoning: null });
}

/**
 * Ticketry's own provider catalogue as accounts, for a Mac whose T3 Code this
 * page cannot read (terminal-only builds and browser development).
 */
export function catalogueAccounts(
  capabilities: readonly ProviderCapabilities[],
): LaunchAccountOption[] {
  return capabilities
    .filter(({ agent }) => agent === "claude" || agent === "codex")
    .map(({ agent, model_aliases = [], model_reasoning_levels = {} }) => ({
      id: CATALOGUE_ACCOUNT,
      provider: agent,
      name: providerDisplayName(agent),
      enabled: true,
      signedIn: true,
      models: model_aliases.map((slug) => ({
        slug,
        name: modelDisplayName(slug),
        aliases: [],
        isDefault: false,
        isHidden: false,
        efforts: (model_reasoning_levels[slug] ?? []).map((id) => ({ id, label: effortDisplayName(id) })),
        defaultEffort: null,
      })),
    }))
    .filter((account) => account.models.length > 0);
}

/** What the stage runs with when nobody picked anything. */
export function defaultLaunch(
  binding: { agent?: string | null; model?: string | null; reasoning?: string | null } | null | undefined,
  global: { provider: string; model: string | null; reasoning: string | null } | null | undefined,
): DefaultLaunch | null {
  if (binding?.agent) {
    return { provider: binding.agent, model: binding.model ?? null, reasoning: binding.reasoning ?? null };
  }
  return global ? { provider: global.provider, model: global.model, reasoning: global.reasoning } : null;
}
