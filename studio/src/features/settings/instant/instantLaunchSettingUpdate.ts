import { declareMutation } from "../../../shared/apollo/declaredMutation";
import {
  LoadInstantLaunchSettingDocument,
  UpdateInstantLaunchSettingDocument,
} from "../generated/instantLaunch.documents";
import {
  decodeInstantLaunchSettings,
  type InstantLaunchSettings,
} from "../instantLaunchSettings";

/**
 * Save the instant launch setting.
 *
 * The read and the update return the same setting type through different root
 * fields, and that type has no `id`, so Apollo cannot normalize it and would
 * leave the read stale. The commit effect writes the authoritative response
 * into the read instead. A scope-and-key type policy is deliberately not used:
 * it would also change how keybinding settings are cached.
 */
export const instantLaunchSettingUpdate = declareMutation({
  document: UpdateInstantLaunchSettingDocument,
  variables: (settings: InstantLaunchSettings) => ({
    initialPrompt: settings.initialPrompt,
    autoClose: settings.autoClose,
  }),
  root: "update_instant_launch_setting",
  membership: (cache, setting) => {
    cache.writeQuery({
      query: LoadInstantLaunchSettingDocument,
      data: { instant_launch_setting: setting },
    });
  },
  result: (setting) => decodeInstantLaunchSettings(setting.value),
});
