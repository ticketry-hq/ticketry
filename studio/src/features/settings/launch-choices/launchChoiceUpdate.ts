import type { ApolloCache } from "@apollo/client";
import { useMemo } from "react";
import { useQuery } from "@apollo/client/react";
import type { FavoriteLaunchModel } from "../../../runtime/launchOptions";
import { studioApolloClient } from "../../../shared/apollo/client";
import { declareMutation, executeDeclaredMutation } from "../../../shared/apollo/declaredMutation";
import {
  LoadLaunchChoicesDocument,
  UpdateLaunchChoiceDocument,
} from "../generated/launchChoices.documents";
import {
  decodeLaunchChoices,
  launchChoiceTarget,
  NO_LAUNCH_CHOICES,
  type LaunchChoices,
  type LaunchChoiceTarget,
  type SavedLaunch,
} from "./launchChoices";

type SavedSetting = {
  readonly scope: string;
  readonly key: string;
  readonly value: unknown;
  readonly updated_at: string;
};

/** The setting has no `id`, so the commit writes the answer into the read. */
const launchChoiceUpdate = declareMutation({
  document: UpdateLaunchChoiceDocument,
  variables: ({ target, value }: { target: string; value: unknown }) => ({ target, value }),
  root: "update_launch_choice_setting" as const,
  membership: (cache: ApolloCache, setting: SavedSetting) => {
    cache.writeQuery({
      query: LoadLaunchChoicesDocument,
      data: { launch_choice_setting: setting },
    });
  },
  result: (setting: SavedSetting): LaunchChoices => decodeLaunchChoices(setting.value),
});

/** Every saved start choice, watched in Apollo; none before the read lands. */
export function useLaunchChoices(): LaunchChoices {
  const { data } = useQuery(LoadLaunchChoicesDocument, { client: studioApolloClient() });
  return useMemo(
    () => data ? decodeLaunchChoices(data.launch_choice_setting?.value) : NO_LAUNCH_CHOICES,
    [data],
  );
}

/** Save a ticket's or stage's choice; an empty one clears it. */
export async function saveLaunchChoice(
  target: LaunchChoiceTarget, value: SavedLaunch | null,
): Promise<void> {
  await executeDeclaredMutation(launchChoiceUpdate, { target: launchChoiceTarget(target), value });
}

export async function saveFavoriteModels(favorites: readonly FavoriteLaunchModel[]): Promise<void> {
  await executeDeclaredMutation(launchChoiceUpdate, { target: "favorites", value: favorites });
}
