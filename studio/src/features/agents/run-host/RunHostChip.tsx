import { isTauri } from "@tauri-apps/api/core";
import { chatAvailable, chatHostInstallRuntime, useChatHostInstall, useChatHostStatus } from "../../agent-chat";
import { useChatDeviceChoices } from "../../agent-chat/server-mode/useChatDeviceChoices";
import { useInstantLaunchSettingQuery } from "../../settings/instant/instantLaunchSettingQuery";
import { useBrowserChatHostInstalled } from "./browserChatHost";
import { runHostChipFor, type RunHostChip as RunHostChipState } from "./runHostChipModel";

const CHIP_CLASS =
  "border border-pane-border px-1 text-[10px] leading-4 text-text-muted";

/** The default launch host as presented by both the button and its chip. */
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

export function RunHostChip({ id, chip }: { id: string; chip: RunHostChipState }) {
  if (chip.kind === "hidden") return null;
  if (chip.kind === "loading") {
    return (
      <span id={id} aria-label="Loading default host" data-run-host="loading" className={CHIP_CLASS}>
        …
      </span>
    );
  }
  return (
    <span id={id} data-run-host={chip.label} className={CHIP_CLASS}>
      {chip.label}
    </span>
  );
}
