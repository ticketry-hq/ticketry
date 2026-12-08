import { isTauri } from "@tauri-apps/api/core";
import { chatAvailable, chatHostInstallRuntime, useChatHostInstall, useChatHostStatus } from "../../agent-chat";
import { useInstantLaunchSettingQuery } from "../../settings/instant/instantLaunchSettingQuery";
import { runHostOverrideFor, type RunHostOverride } from "./runHostOverrideModel";

/** The per-run host menu's inputs from the chat host status and the stored default. */
export function useRunHostOverride(): RunHostOverride {
  const hostState = useChatHostStatus().state;
  const install = useChatHostInstall();
  const setting = useInstantLaunchSettingQuery();
  return runHostOverrideFor({
    browser: !isTauri(),
    chatBuild: chatAvailable(),
    hostState,
    defaultHost: setting.data?.defaultHost,
    installRuntime: chatHostInstallRuntime() !== null,
    install,
  });
}
