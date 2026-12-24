import { createBrowserRuntime } from "./browserRuntime";
import type { RuntimeStartupConfiguration, StudioRuntime } from "./contract";

export type { PlannerEndpoint } from "./plannerEndpoint";

export type {
  AgentChatEndpoint,
  AgentChatFrame,
  AgentChatRuntime,
  AgentChatStateEvent,
  AgentChatViewState,
  AgentChatViewsRuntime,
  RemoteAgentChatViewsRuntime,
  ChatHostState,
  ChatHostStatus,
  AppUpdateCheckErrorCode,
  AppUpdateCheckResult,
  AppUpdateOperationErrorCode,
  AppUpdateProgress,
  AppUpdateProgressListener,
  AppUpdatesRuntime,
  BrowserRunItemRuntime,
  CrashCollectionOutcome,
  CrashReportsRuntime,
  DirectoryTrustResult,
  DirectoryTrustStatus,
  GlobalMcpConnectionResult,
  GlobalMcpProviderResult,
  GlobalMcpSetupResult,
  RuntimeCapabilities,
  ServiceHealth,
  ServiceHealthListener,
  RuntimeStartupConfiguration,
  SettingsRoutes,
  StudioPlatform,
  StudioRuntime,
  UserNoticeListener,
  WorkTrackerGraphQlExecute,
  WorkTrackerReadRoutes,
} from "./contract";
export type {
  LaunchkeyMidiPorts,
  LaunchkeyMidiRuntime,
  LaunchkeyMidiSelection,
  LaunchkeyRuntime,
} from "./launchkey";
export { inertLaunchkeyRuntime } from "./launchkey";
export type {
  ConnectGuide,
  PhoneAccessRuntime,
  PhoneAddressCheck,
  PhoneConnectStatusEvent,
  PhoneDevice,
  PhoneOverview,
  PhonePairingCheck,
  PhonePairingView,
  PhoneRevokeResult,
  PhoneRoute,
  T3ConnectStatus,
  TailscaleGuide,
} from "./phoneAccess";
export { PhoneAccessFailure } from "./phoneAccess";
export type {
  PhoneLinkCode,
  PhoneLinkDevice,
  PhoneLinkRuntime,
  PhoneLinkStatus,
} from "./phoneLinkSettings";
export { AppUpdateCheckError, AppUpdateOperationError } from "./contract";
export {
  USER_NOTICE_SEVERITIES,
  validateUserNotice,
  validateUserNotices,
  type UserNotice,
  type UserNoticeSeverity,
} from "./userNotice";
export { createBrowserRuntime } from "./browserRuntime";

let installedRuntime: StudioRuntime | null = null;
let fallbackRuntime: StudioRuntime | null = null;

function defaultBrowserRuntime(): StudioRuntime {
  fallbackRuntime ??= createBrowserRuntime({
    environment: {
      VITE_GRAPHQL_API: import.meta.env.VITE_GRAPHQL_API,
    },
  });
  return fallbackRuntime;
}

/** Install the runtime before the React application mounts. */
export function initializeStudioRuntime(runtime: StudioRuntime): void {
  // Read once during startup so malformed configuration fails before any API
  // or socket can be opened.
  runtime.startup();
  installedRuntime = runtime;
}

export function initializeBrowserRuntime(): void {
  initializeStudioRuntime(defaultBrowserRuntime());
}

export function studioRuntime(): StudioRuntime {
  return installedRuntime ?? defaultBrowserRuntime();
}

export function runtimeConfiguration(): RuntimeStartupConfiguration {
  return studioRuntime().startup();
}

/** The transport the project status subscription opens on, if any. */
export function statusStreamTransport() {
  return studioRuntime().statusStream();
}

/** The WebSocket URL the browser terminal client attaches through. */
export function terminalWebSocketUrl(): string {
  const endpoint = studioRuntime().terminalWebSocketUrl?.();
  if (!endpoint) {
    throw new Error("This Studio platform has no browser terminal WebSocket endpoint.");
  }
  return endpoint;
}
