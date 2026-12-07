import type { ApolloCache } from "@apollo/client";
import { declareMutation } from "../../../shared/apollo/declaredMutation";
import {
  LoadInstantLaunchSettingDocument,
  UpdateInstantLaunchDefaultHostDocument,
  UpdateInstantLaunchSettingDocument,
} from "../generated/instantLaunch.documents";
import {
  decodeInstantLaunchSettings,
  type DefaultHost,
  type InstantLaunchSettings,
} from "../instantLaunchSettings";

/** A starter-prompt save. It never names the host, so the server keeps its own. */
export interface InstantLaunchSettingWrite {
  initialPrompt: string;
  autoClose: boolean;
}

/** A default-host save, sent with the saved prompt and auto-close. */
export interface InstantLaunchDefaultHostWrite extends InstantLaunchSettingWrite {
  defaultHost: DefaultHost;
}

type SavedSetting = {
  readonly scope: string;
  readonly key: string;
  readonly value: unknown;
  readonly updated_at: string;
};

/**
 * The read and the update return the same setting type through different root
 * fields, and that type has no `id`, so Apollo cannot normalize it and would
 * leave the read stale. The commit effect writes the authoritative response
 * into the read instead. A scope-and-key type policy is deliberately not used:
 * it would also change how keybinding settings are cached.
 */
const settingCommit = {
  root: "update_instant_launch_setting" as const,
  membership: (cache: ApolloCache, setting: SavedSetting) => {
    cache.writeQuery({
      query: LoadInstantLaunchSettingDocument,
      data: { instant_launch_setting: setting },
    });
  },
  result: (setting: SavedSetting): InstantLaunchSettings => decodeInstantLaunchSettings(setting.value),
};

/** Save the starter prompt and auto-close. */
export const instantLaunchSettingUpdate = declareMutation({
  document: UpdateInstantLaunchSettingDocument,
  variables: (settings: InstantLaunchSettingWrite) => ({
    initialPrompt: settings.initialPrompt,
    autoClose: settings.autoClose,
  }),
  ...settingCommit,
});

/** Save the default host. */
export const instantLaunchDefaultHostUpdate = declareMutation({
  document: UpdateInstantLaunchDefaultHostDocument,
  variables: (settings: InstantLaunchDefaultHostWrite) => ({
    initialPrompt: settings.initialPrompt,
    autoClose: settings.autoClose,
    defaultHost: settings.defaultHost,
  }),
  ...settingCommit,
});
