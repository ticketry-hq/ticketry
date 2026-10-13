import type { PlannerEndpoint } from "./plannerEndpoint";
import type { UserNotice } from "./userNotice";
import type { TypedDocumentNode } from "../graphql-foundation/typedDocument";
import type { CreateGraphQlTransportProxy } from "./graphQlTransport";
import type { LaunchkeyRuntime } from "./launchkey";
import type { Edition } from "../shared/config/edition";

export type StudioPlatform = "browser" | "desktop";

export interface RuntimeCapabilities {
  /**
   * Whether this platform can serve the project status subscription. The
   * desktop uses its in-process transport and browser development uses the
   * Rust adapter's streaming HTTP transport.
   */
  readonly statusFeed: boolean;
  readonly nativeLifecycle: boolean;
  readonly serviceSupervision: boolean;
  readonly nativeTerminal: boolean;
  readonly nativeFolderPicker: boolean;
  readonly appUpdates: boolean;
}

/** Process-independent desktop service state, including actionable failures. */
export interface ServiceHealth {
  readonly state:
    | "starting"
    | "migrating"
    | "ready"
    | "recovering"
    | "degraded"
    | "failed";
  readonly service: string | null;
  readonly message: string | null;
  readonly logPointer: string | null;
}

export type ServiceHealthListener = (health: ServiceHealth) => void;
export type UserNoticeListener = (notice: UserNotice) => void;

export type WorkTrackerGraphQlExecute = <TResult, TVariables>(
  document: TypedDocumentNode<TResult, TVariables>,
  variables: TVariables,
) => Promise<TResult>;

export interface WorkTrackerReadRoutes<TResult> {
  readonly graphQl: (execute: WorkTrackerGraphQlExecute) => Promise<TResult>;
}

export type SettingsRoutes<TResult> = WorkTrackerReadRoutes<TResult>;

export interface RuntimeStartupConfiguration {
  readonly runtimeInstance?: string;
  /**
   * Informational only: the edition the Rust host was compiled as, for e2e
   * assertions against stale binaries. Rendering never reads it; gating uses
   * `editionHas()` from the frontend's own compiled edition.
   */
  readonly edition?: Edition;
  readonly plannerEndpoint?: PlannerEndpoint | null;
  readonly serviceHealth: ServiceHealth;
  readonly initialNotices: readonly UserNotice[];
}

export interface AppUpdateCheckResult {
  readonly installedVersion: string;
  readonly status: "current" | "available";
  readonly availableVersion?: string;
  readonly notes?: string;
}

export type AppUpdateCheckErrorCode =
  | "update_feed_unreachable"
  | "update_manifest_invalid"
  | "update_check_failed";

/** Actionable failure from a stable channel update check. */
export class AppUpdateCheckError extends Error {
  readonly name = "AppUpdateCheckError";
  readonly retryable = true;

  constructor(
    readonly code: AppUpdateCheckErrorCode,
    message: string,
  ) {
    super(message);
  }
}

export type AppUpdateOperationErrorCode =
  | "update_signature_invalid"
  | "update_download_failed"
  | "update_operation_failed";

/** Actionable failure while applying or restarting into an update. */
export class AppUpdateOperationError extends Error {
  readonly name = "AppUpdateOperationError";

  constructor(
    readonly code: AppUpdateOperationErrorCode,
    message: string,
    readonly retryable: boolean,
  ) {
    super(message);
  }
}

export interface AppUpdateProgress {
  readonly receivedBytes: number;
  readonly totalBytes?: number;
}

export type AppUpdateProgressListener = (progress: AppUpdateProgress) => void;

export interface AppUpdatesRuntime {
  readonly check: () => Promise<AppUpdateCheckResult>;
  readonly downloadAndInstall: () => Promise<void>;
  readonly restart: () => Promise<void>;
  readonly subscribeProgress: (
    listener: AppUpdateProgressListener,
  ) => () => void;
}

export interface CrashCollectionOutcome {
  readonly status: "none" | "report_collected";
}

export interface CrashReportsRuntime {
  readonly latestCollectionOutcome: () => Promise<CrashCollectionOutcome>;
  readonly revealFolder: () => Promise<void>;
}

export type DirectoryTrustStatus =
  | "already_trusted"
  | "approval_required"
  | "denied"
  | "unsupported"
  | "prepared";

export interface DirectoryTrustResult {
  readonly status: DirectoryTrustStatus;
  readonly approval: string | null;
  /** Canonical directory inspected by the provider host. */
  readonly directory?: string;
}

/** Safe result of initializing the provider's configured connection and heartbeat. */
export interface GlobalMcpConnectionResult {
  readonly outcome: "checking" | "connected" | "failed" | "skipped";
  readonly reason: string | null;
}

/** Safe provider-specific outcome of an explicit installation attempt. */
export interface GlobalMcpProviderResult {
  readonly provider: "claude" | "codex";
  readonly outcome: "registered" | "updated" | "unchanged" | "skipped" | "failed";
  readonly reason: string | null;
  readonly connection?: GlobalMcpConnectionResult;
}

export interface GlobalMcpSetupResult {
  readonly providers: readonly GlobalMcpProviderResult[];
}

/** Platform-neutral boundary consumed by the shared Studio application. */
export interface StudioRuntime {
  readonly platform: StudioPlatform;
  readonly capabilities: RuntimeCapabilities;
  readonly appUpdates: AppUpdatesRuntime;
  readonly crashReports?: CrashReportsRuntime;
  /** The configured GraphQL transport used by both imperative reads and Apollo. */
  readonly graphQlTransport: CreateGraphQlTransportProxy;
  readonly launchkey: LaunchkeyRuntime;
  readWorkTracker<TResult>(
    routes: WorkTrackerReadRoutes<TResult>,
  ): Promise<TResult>;
  /** Route a WorkTracker command to the platform's sole configured writer. */
  writeWorkTracker<TResult>(
    routes: WorkTrackerReadRoutes<TResult>,
  ): Promise<TResult>;
  readSettings<TResult>(routes: SettingsRoutes<TResult>): Promise<TResult>;
  writeSettings<TResult>(routes: SettingsRoutes<TResult>): Promise<TResult>;
  /**
   * The transport the project status subscription opens on, or null where the
   * platform has none.
   */
  statusStream(): CreateGraphQlTransportProxy | null;
  /**
   * The derived WebSocket URL a browser terminal client attaches through, when
   * this platform serves terminal bytes over HTTP. Optional because the
   * desktop attaches through its own Tauri viewer commands.
   */
  terminalWebSocketUrl?(): string;
  /**
   * The URL a registered document or one of its relative assets is served
   * from. Sandboxed HTML navigates to it and resolves its own relative assets
   * against it, so the path shape must mirror the document's directory levels
   * on every platform. The desktop serves these bytes from its own read-only
   * protocol; browser development still reads them over the legacy host route.
   */
  documentUrl(documentId: string, relPath: string): string;
  /** Desktop-only durable directory trust. Browser development needs no host preparation. */
  prepareDirectoryTrust?(
    provider: string,
    directory: string,
    approval: string | null,
  ): Promise<DirectoryTrustResult>;
  /**
   * Desktop-only: register the user-level Claude and Codex MCP entries if the
   * persisted setup decision is an acceptance, returning both outcomes on every
   * explicit attempt. Browser development never registers, so it omits this.
   */
  applyGlobalMcpSetup?(): Promise<GlobalMcpSetupResult>;
  /** Recheck configured provider connections without rewriting configuration. */
  checkGlobalMcpConnections?(): Promise<GlobalMcpSetupResult>;
  pickFolder(): Promise<string | null>;
  /** Offered startup recovery; omitted runtimes require a normal restart. */
  readonly serviceRecovery?: "retry" | "restart";
  retryServices(): Promise<void>;
  /** Re-read the current listener after background startup or a service failure. */
  plannerEndpoint?(): Promise<PlannerEndpoint | null>;
  startup(): RuntimeStartupConfiguration;
  subscribeServiceHealth(listener: ServiceHealthListener): () => void;
  subscribeUserNotices(listener: UserNoticeListener): () => void;
}
