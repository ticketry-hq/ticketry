import { isTauri } from "@tauri-apps/api/core";
import { chatAvailable, chatHostInstallRuntime, useChatHostInstall, useChatHostStatus } from "../../agent-chat";
import { useChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { useInstantLaunchSettingQuery } from "../../settings/instant/instantLaunchSettingQuery";
import { useBrowserChatHostInstalled } from "./browserChatHost";
import { runHostChipFor, type RunHostChip as RunHostChipState } from "./runHostChipModel";

/** The host a plain start uses, as the start box shows it. */
export function useRunHostChip(): RunHostChipState {
  const browser = !isTauri();
  const hostState = useChatHostStatus().state;
  const install = useChatHostInstall();
  const browserChatHost = useBrowserChatHostInstalled(browser);
  const setting = useInstantLaunchSettingQuery();
  const devices = useChatDeviceChoices();
  const hasDeviceState = !browser && devices !== null && install?.state !== "unsupported";
  return runHostChipFor({
    browser,
    browserChatHost,
    chatBuild: chatAvailable(),
    hostState,
    hasDeviceState,
    defaultHost: setting.data?.defaultHost,
    installRuntime: chatHostInstallRuntime() !== null,
    install,
    loading: setting.loading,
    failed: Boolean(setting.error),
  });
}
