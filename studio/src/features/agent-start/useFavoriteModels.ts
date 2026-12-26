import { apiErrorMessage } from "../../shared/api/errors";
import { toast } from "../../state/clientStore";
import { saveFavoriteModels, useLaunchChoices } from "../settings";
import type { FoundModel } from "./startModel";
import { useStartOptions } from "./startOptions";

export const reportChoiceSave = (error: unknown) =>
  toast.error(`Your choice could not be saved: ${apiErrorMessage(error)}`);

/** Starred models: T3 Code's until the person stars one here. */
export function useFavoriteModels() {
  const saved = useLaunchChoices().favorites;
  const { options } = useStartOptions();
  const favorites = saved ?? options?.favorites ?? [];
  const toggleFavorite = ({ account, model }: FoundModel) => {
    const same = (favorite: { provider: string; model: string }) =>
      favorite.provider === account.provider && favorite.model === model.slug;
    void saveFavoriteModels(favorites.some(same)
      ? favorites.filter((favorite) => !same(favorite))
      : [...favorites, { provider: account.provider, model: model.slug }]).catch(reportChoiceSave);
  };
  return { favorites, toggleFavorite };
}
