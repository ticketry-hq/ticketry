import type { DesktopInvoke } from "./desktopRuntime";
import type { LaunchOptions, LaunchOptionsRuntime, WaitingLaunch } from "./launchOptions";

function readOptions(value: LaunchOptions): LaunchOptions {
  if (!Array.isArray(value?.macs) || !Array.isArray(value.favorites) || value.macs.some((mac) =>
    typeof mac?.name !== "string" || typeof mac.isLocal !== "boolean" || !Array.isArray(mac.accounts))) {
    throw new Error("Ticketry could not read the models each Mac can run.");
  }
  return value;
}

export function desktopLaunchOptions(invoke: DesktopInvoke): LaunchOptionsRuntime {
  return {
    read: async () => readOptions(await invoke<LaunchOptions>("desktop_launch_options")),
    waiting: async (issueId) => {
      const waiting = await invoke<WaitingLaunch | null>("desktop_waiting_launch", { issueId });
      return typeof waiting?.message === "string" ? waiting : null;
    },
  };
}
