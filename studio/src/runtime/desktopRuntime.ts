import type { PrepareBoardModuleFolder } from "./moduleRepository";
import type { GlobalMcpSetupResult, StudioRuntime } from "./contract";
import { validateDesktopConfiguration } from "./desktopRuntimeConfiguration";
import { desktopAppUpdates } from "./desktopAppUpdates";
import { desktopDirectoryTrust } from "./desktopDirectoryTrust";
import { desktopCrashReports } from "./desktopCrashReports";
import { desktopRuntimeEvents } from "./desktopRuntimeEvents";
import {
  executeGraphQlTransport,
  type CreateGraphQlTransportProxy,
} from "./graphQlTransport";
import { createTauRPCProxy } from "../graphql-foundation/generated/taurpc";
import { desktopDocumentUrl } from "./documentAssetUrl";
import { desktopLaunchkeyMidi } from "./desktopLaunchkeyMidi";
import { desktopAgentChat } from "./desktopAgentChat";
import { desktopPhoneLink } from "./desktopPhoneLink";
import type { LaunchkeyMidiRuntime } from "./launchkey";
import { desktopChatMove } from "./desktopChatMove";
import { desktopT3WorktreeAdoption } from "./desktopT3WorktreeAdoption";
import { desktopLaunchOptions } from "./desktopLaunchOptions";
import { desktopBoardSharing } from "./desktopBoardSharing";

type DesktopCommand =
  | "desktop_runtime_configuration"
  | "desktop_board_sharing_status"
  | "desktop_activate_board_sharing"
  | "desktop_leave_board"
  | "desktop_launch_on_board_mac"
  | "desktop_launch_options"
  | "desktop_waiting_launch"
  | "desktop_board_chat_move_targets"
  | "desktop_move_board_chat"
  | "desktop_preview_t3_worktree_adoption"
  | "desktop_adopt_t3_worktree"
  | "desktop_unlink_t3_worktree"
  | "desktop_board_join_preview"
  | "desktop_board_join"
  | "desktop_retry_services"
  | "desktop_pick_folder"
  | "desktop_update_check"
  | "desktop_update_download_and_install"
  | "desktop_update_restart"
  | "desktop_latest_crash_collection_outcome"
  | "desktop_reveal_crash_report_folder"
  | "desktop_prepare_directory_trust"
  | "desktop_prepare_board_module_folder"
  | "desktop_apply_global_mcp_setup"
  | "desktop_check_global_mcp_connections"
  | "desktop_toggle_handy_transcription"
  | "viewer_input"
  | "agent_chat_endpoint"
  | "agent_chat_select"
  | "agent_chat_open_remote_in_t3"
  | "agent_chat_place"
  | "agent_chat_deselect"
  | "agent_chat_set_overlay"
  | "agent_chat_focus"
  | "agent_chat_close"
  | "agent_chat_host_restart"
  | "phone_access_read"
  | "phone_access_save_route"
  | "phone_pairing_create"
  | "phone_pairing_check"
  | "phone_pairing_withdraw"
  | "phone_device_revoke"
  | "phone_link_status"
  | "phone_link_set_enabled"
  | "phone_link_create_code"
  | "phone_link_remove_device"
  | "agent_chat_host_install_status"
  | "agent_chat_host_install"
  | "agent_chat_host_install_cancel"
  | "agent_chat_host_install_from_file"
  | "agent_chat_host_reinstall"
  | "agent_chat_server_read"
  | "agent_chat_server_connect"
  | "agent_chat_server_set_mode"
  | "agent_chat_server_check"
  | "agent_chat_server_disconnect";

export type DesktopInvoke = <T>(
  command: DesktopCommand,
  args?: Record<string, unknown>,
) => Promise<T>;
export type DesktopRuntimeListen = (
  event:
    | "desktop-service-health"
    | "desktop-board-membership-changed"
    | "desktop-user-notice"
    | "desktop-update-progress"
    | "agent-chat-state"
    | "chat-host-status"
    | "chat-devices-changed"
    | "phone-connect-status"
    | "chat-host-install",
  handler: (event: { payload: unknown }) => void,
) => Promise<() => void>;

export interface DesktopRuntimeOptions {
  readonly invoke: DesktopInvoke;
  readonly listen?: DesktopRuntimeListen;
  readonly createGraphQlProxy?: CreateGraphQlTransportProxy;
  readonly launchkeyMidi?: LaunchkeyMidiRuntime;
}

function validatePickedFolder(value: unknown): string | null {
  if (value === null) return null;
  if (
    typeof value === "string" &&
    (value.startsWith("/") ||
      /^[A-Za-z]:[\\/]/.test(value) ||
      value.startsWith("\\\\"))
  ) {
    return value;
  }
  throw new Error("Desktop initialization failed: picked folder must be an absolute path or null");
}

/** Load the desktop-only startup values before the shared Studio mounts. */
export async function createDesktopRuntime({
  invoke,
  listen,
  createGraphQlProxy = createTauRPCProxy,
  launchkeyMidi = desktopLaunchkeyMidi,
}: DesktopRuntimeOptions): Promise<StudioRuntime> {
  const startup = validateDesktopConfiguration(
    await invoke<unknown>("desktop_runtime_configuration"),
  );
  const readWorkTracker: StudioRuntime["readWorkTracker"] = (routes) =>
    routes.graphQl((document, variables) => executeGraphQlTransport(
      document,
      variables,
      createGraphQlProxy,
    ));
  const { boardSharing, readBoardSharingStatus, subscribeToMembershipRefresh } = desktopBoardSharing(invoke, listen);

  return Object.freeze({
    platform: "desktop" as const,
    serviceRecovery: "restart" as const,
    graphQlTransport: createGraphQlProxy,
    launchkey: Object.freeze({
      midi: () => launchkeyMidi,
      toggleHandyTranscription: async () => {
        await invoke<void>("desktop_toggle_handy_transcription").catch(() => {});
      },
      submitTerminal: async (viewerHandle: string) => {
        await invoke<void>("viewer_input", { viewerHandle, data: [13] });
      },
    }),
    capabilities: Object.freeze({
      statusFeed: true,
      nativeLifecycle: false,
      serviceSupervision: true,
      nativeTerminal: false,
      nativeFolderPicker: true,
      appUpdates: true,
    }),
    readWorkTracker,
    writeWorkTracker: readWorkTracker,
    readSettings: readWorkTracker,
    writeSettings: readWorkTracker,
    statusStream: () => createGraphQlProxy,
    documentUrl: (documentId: string, relPath: string) =>
      desktopDocumentUrl(documentId, relPath),
    attachmentUrl: (attachmentId: string) => desktopDocumentUrl("attachments", attachmentId),
    prepareDirectoryTrust: desktopDirectoryTrust(invoke),
    prepareBoardModuleFolder: (request: PrepareBoardModuleFolder) => invoke<void>("desktop_prepare_board_module_folder", { ...request }),
    applyGlobalMcpSetup: () =>
      invoke<GlobalMcpSetupResult>("desktop_apply_global_mcp_setup"),
    checkGlobalMcpConnections: () =>
      invoke<GlobalMcpSetupResult>("desktop_check_global_mcp_connections"),
    appUpdates: desktopAppUpdates(invoke, listen),
    crashReports: desktopCrashReports(invoke),
    agentChat: desktopAgentChat(invoke, listen),
    phoneLink: desktopPhoneLink(invoke),
    chatMove: desktopChatMove(invoke, listen, subscribeToMembershipRefresh),
    t3WorktreeAdoption: desktopT3WorktreeAdoption(invoke),
    launchOptions: desktopLaunchOptions(invoke),
    boardSharing,
    readBoardSharingStatus,
    pickFolder: async () =>
      validatePickedFolder(await invoke<unknown>("desktop_pick_folder")),
    retryServices: async () => {
      await invoke<void>("desktop_retry_services");
    },
    plannerEndpoint: async () => validateDesktopConfiguration(
      await invoke<unknown>("desktop_runtime_configuration"),
    ).plannerEndpoint ?? null,
    startup: () => startup,
    ...desktopRuntimeEvents(startup, invoke, listen),
  });
}
