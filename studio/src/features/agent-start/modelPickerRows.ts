import type { FavoriteLaunchModel, LaunchAccountOption } from "../../runtime/launchOptions";
import { accountDisplayName, modelDisplayName } from "./modelNames";
import { accountUsable, type FoundModel } from "./startModel";

export const FAVOURITES = "favourites";

/** Accounts from Ticketry's own list have no id, so the provider is part of the key. */
export const accountKey = (account: LaunchAccountOption) => `${account.provider}:${account.id}`;

export const rowKey = ({ account, model }: FoundModel) => `${accountKey(account)}|${model.slug}`;

export const isFavorite = (favorites: readonly FavoriteLaunchModel[], { account, model }: FoundModel) =>
  favorites.some((favorite) => favorite.provider === account.provider && favorite.model === model.slug);

const everyRow = (accounts: readonly LaunchAccountOption[]): FoundModel[] =>
  accounts.filter(accountUsable).flatMap((account) =>
    account.models.filter((model) => !model.isHidden).map((model) => ({ account, model })));

/** What the list shows: a search crosses every account; else the chosen tab. */
export function pickerRows(
  accounts: readonly LaunchAccountOption[], favorites: readonly FavoriteLaunchModel[], tab: string, search: string,
): FoundModel[] {
  const words = search.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const rows = everyRow(accounts);
  if (words.length > 0) {
    return rows.filter(({ account, model }) => {
      const text = `${model.name} ${modelDisplayName(model.slug)} ${model.slug} ${accountDisplayName(account.provider, account.name)}`.toLowerCase();
      return words.every((word) => text.includes(word));
    });
  }
  return tab === FAVOURITES
    ? rows.filter((row) => isFavorite(favorites, row))
    : rows.filter(({ account }) => accountKey(account) === tab);
}

/** Favourites when this Mac has one, else the first account that works. */
export function openingTab(
  accounts: readonly LaunchAccountOption[], favorites: readonly FavoriteLaunchModel[],
): string {
  if (everyRow(accounts).some((row) => isFavorite(favorites, row))) return FAVOURITES;
  const first = accounts.find(accountUsable) ?? accounts[0];
  return first ? accountKey(first) : FAVOURITES;
}

/** A letter on the mark, only where one provider has several accounts. */
export function accountBadge(accounts: readonly LaunchAccountOption[], account: LaunchAccountOption): string | null {
  const shared = accounts.filter((other) => other.provider === account.provider && accountUsable(other)).length > 1;
  return shared && accountUsable(account) ? account.name.charAt(0).toUpperCase() : null;
}
