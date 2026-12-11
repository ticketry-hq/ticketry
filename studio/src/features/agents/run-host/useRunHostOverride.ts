import { isTauri } from "@tauri-apps/api/core";
import { chatAvailable, chatHostInstallRuntime, useChatHostInstall, useChatHostStatus } from "../../agent-chat";
import { useChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { useInstantLaunchSettingQuery } from "../../settings/instant/instantLaunchSettingQuery";
import { runHostOverrideFor, type RunHostOverride } from "./runHostOverrideModel";

/** The per-run host menu's inputs from the chat host status and the stored default. */
export function useRunHostOverride(): RunHostOverride {
  const host = useChatHostStatus();
  const install = useChatHostInstall();
  const setting = useInstantLaunchSettingQuery();
  const chatDevices = useChatDeviceChoices();
  if (chatDevices && isTauri() && chatAvailable() && install?.state !== "unsupported") {
    const saved = setting.data?.defaultHost;
    return {
      offered: true,
      defaultHost: saved === undefined ? null : saved === "t3_thread" ? "t3_thread" : "terminal",
      chatNote: chatDevices.defaultDevice.unavailable,
      chatDevices,
    };
  }
  return runHostOverrideFor({
    browser: !isTauri(),
    chatBuild: chatAvailable(),
    hostState: host.state,
    hostReason: host.reason,
    defaultHost: setting.data?.defaultHost,
    installRuntime: chatHostInstallRuntime() !== null,
    install,
  });
}
