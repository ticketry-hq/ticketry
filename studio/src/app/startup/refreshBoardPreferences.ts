import type { BoardPreference } from "../../features/agents/status";
import {
  LoadInstantLaunchSettingDocument,
  LoadKeybindingSettingDocument,
  LoadLaunchChoicesDocument,
  LoadProviderCatalogDocument,
} from "../../features/settings";
import { studioApolloClient } from "../../shared/apollo/client";
import { studioKeymapRegistry } from "../navigation/keymapRegistry";

/** Reuse the Settings queries that the app already watches. The status fact
 * contains keys only, so the local backend still resolves the Person scope. */
export function refreshBoardPreferences(keys: readonly BoardPreference[]): void {
  const client = studioApolloClient();
  const reads = new Set(keys);
  if (reads.has("keybindings")) {
    void client.query({ query: LoadKeybindingSettingDocument, fetchPolicy: "network-only" })
      .then(({ data }) => {
        if (data) studioKeymapRegistry.setOverrides(data.keybinding_setting?.value ?? null);
      }).catch(() => undefined);
  }
  if (reads.has("instant_launch")) {
    void client.query({ query: LoadInstantLaunchSettingDocument, fetchPolicy: "network-only" })
      .catch(() => undefined);
  }
  if (reads.has("launch_choices")) {
    void client.query({ query: LoadLaunchChoicesDocument, fetchPolicy: "network-only" })
      .catch(() => undefined);
  }
  if (reads.has("provider_catalog")) {
    void client.query({ query: LoadProviderCatalogDocument, fetchPolicy: "network-only" })
      .catch(() => undefined);
  }
}
