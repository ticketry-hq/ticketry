import { isTauri } from "@tauri-apps/api/core";
import { chatAvailable, chatHostInstallRuntime, useChatHostInstall, useChatHostStatus } from "../../agent-chat";
import { useInstantLaunchSettingQuery } from "../../settings/instant/instantLaunchSettingQuery";
import { useBrowserChatHostInstalled } from "./browserChatHost";
import { runHostChipFor } from "./runHostChipModel";

const CHIP_CLASS =
  "border border-pane-border px-1 text-[10px] leading-4 text-text-muted";

/**
 * Where a plain Run starts its agent: 'Terminal' or 'Chat', from the stored
 * default. Display only; the per-run choice is the host menu (S6).
 */
export function RunHostChip({ id }: { id: string }) {
  const browser = !isTauri();
  const hostState = useChatHostStatus().state;
  const install = useChatHostInstall();
  const browserChatHost = useBrowserChatHostInstalled(browser);
  const setting = useInstantLaunchSettingQuery();
  const chip = runHostChipFor({
    browser,
    browserChatHost,
    chatBuild: chatAvailable(),
    hostState,
    defaultHost: setting.data?.defaultHost,
    installRuntime: chatHostInstallRuntime() !== null,
    install,
    loading: setting.loading,
    failed: Boolean(setting.error),
  });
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
