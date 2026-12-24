import type { ChatMoveRuntime } from "./moveChat";
import type { T3WorktreeAdoptionRuntime } from "./t3WorktreeAdoption";
import type { LaunchOptionsRuntime, LaunchPick } from "./launchOptions";
import type { PrepareBoardModuleFolder } from "./moduleRepository";
import type { BoardSharingRuntime, BoardSharingStatus } from "./boardSharing";
import type { PlannerEndpoint } from "./plannerEndpoint";
import type { UserNotice } from "./userNotice";
import type { TypedDocumentNode } from "../graphql-foundation/typedDocument";
import type { CreateGraphQlTransportProxy } from "./graphQlTransport";
import type { LaunchkeyRuntime } from "./launchkey";
import type { PhoneAccessRuntime } from "./phoneAccess";
import type { PhoneLinkRuntime } from "./phoneLinkSettings";
import type { ChatHostInstallAnswer, ChatHostInstallStatus } from "./chatHostInstallPayload";
import type { ChatServerAnswer, ChatServerDisconnectAnswer, ChatServerMode } from "./chatServerPayload";
import type { Edition } from "../shared/config/edition";

export type StudioPlatform = "browser" | "desktop" | "phone";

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

/**
 * The public view of a T3 chat endpoint: where its page lives and which thread
 * each agent run uses. It never carries a credential.
 */
export interface AgentChatEndpoint {
  readonly origin: string;
  readonly environmentId: string;
  readonly threads: Readonly<Record<string, string>>;
}

/** The chat view states the desktop host reports for a run's selection. */
export type AgentChatViewState =
  | "loading"
  | "live"
  | "returning"
  | "signing-in"
  | "sign-in-failed"
  | "wandered"
  | "host-unreachable"
  | "thread-archived"
  | "thread-missing"
  | "remote-version-mismatch"
  | "remote-version-mismatch-no-external";

export interface AgentChatStateEvent {
  readonly runId: string;
  readonly selection: number;
  readonly state: AgentChatViewState;
}

/** Logical CSS pixels of the chat tab body in the main page. */
export interface AgentChatFrame {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly viewportWidth: number;
  readonly viewportHeight: number;
}

/**
 * Desktop-only native chat views placed over the chat tab body. The host owns
 * visibility; the page selects, places, deselects and reports overlays.
 */
export interface AgentChatViewsRuntime {
  select(runId: string, selection: number): Promise<void>;
  place(runId: string, frame: AgentChatFrame): Promise<void>;
  deselect(runId: string, selection: number): Promise<void>;
  setOverlay(open: boolean): Promise<void>;
  focus(runId: string): Promise<void>;
  close(runId: string): Promise<void>;
  /** Resolves once the listener is registered; returns its release. */
  subscribeState(
    listener: (event: AgentChatStateEvent) => void,
  ): Promise<() => void>;
}

/**
 * The supervised chat host's status. `unknown` is the page's own state before
 * the host has said anything: the host reports its status when it starts and
 * on each change, and a page that loads later hears only the changes.
 */
export type ChatHostState =
  | "unknown"
  | "off"
  | "starting"
  | "ready"
  | "unreachable"
  | "failed"
  | "versionMismatch";

export interface ChatHostStatus {
  readonly state: ChatHostState;
  /**
   * Why it failed: homeInUse, managedPolicy, signInRefused, spawnFailed,
   * gaveUp, settingsRefused, executableChanged (the installed `t3` no longer
   * matches the pin; only Reinstall helps).
   */
  readonly reason: string | null;
  /** The release found and the one expected, for a version mismatch. */
  readonly found: string | null;
  readonly expected: string | null;
}

/**
 * The pinned chat host's install (D-43). Commands answer the status after
 * acting, or a refusal (unsupported, external, notOwned, busy); no path
 * crosses this boundary: a file comes from the desktop's own chooser.
 */
export interface ChatHostInstallRuntime {
  status(): Promise<ChatHostInstallStatus>;
  /** The status, then every change. Resolves once the listener is registered; returns its release. */
  subscribe(listener: (status: ChatHostInstallStatus) => void): Promise<() => void>;
  install(): Promise<ChatHostInstallAnswer>;
  /** Stops a download, keeping what arrived. */
  cancel(): Promise<ChatHostInstallAnswer>;
  /** Opens the desktop's chooser for a release archive; cancelling it changes nothing. */
  installFromFile(): Promise<ChatHostInstallAnswer>;
  reinstall(): Promise<ChatHostInstallAnswer>;
}

/** Page-facing chat device commands. Pairing credentials stay in the native runtime. */
export interface ChatServerRuntime {
  /** Polls the server now, then answers the state. */
  read(): Promise<ChatServerAnswer>;
  /** Signs in with a pasted T3 Code pairing link. */
  connect(link: string): Promise<ChatServerAnswer>;
  setMode(mode: ChatServerMode, environmentId?: string): Promise<ChatServerAnswer>;
  disconnect(environmentId?: string): Promise<ChatServerDisconnectAnswer>;
  check?(environmentId?: string): Promise<ChatServerAnswer>;
  subscribeDevices?(onChanged: () => void): Promise<() => void>;
}

export interface RemoteAgentChatViewsRuntime extends AgentChatViewsRuntime {
  /** Ask the native owner to open the verified destination thread externally. */
  openInT3?(runId: string): Promise<void>;
}

export interface AgentChatRuntime {
  /** The endpoint's public view, or null when this launch has none. */
  endpoint(): Promise<AgentChatEndpoint | null>;
  /**
   * The chat host's status, then every change. Resolves once the listener
   * is registered; returns its release.
   */
  subscribeHostStatus(
    listener: (status: ChatHostStatus) => void,
  ): Promise<() => void>;
  /** Retry: bring the chat host up again now. False when no host runs here. */
  restartHost(): Promise<boolean>;
  /** Present only where the platform can host a chat view (desktop). */
  readonly views?: AgentChatViewsRuntime;
  /** Present when a verified remote thread route is available. */
  readonly remoteViews?: RemoteAgentChatViewsRuntime;
  /**
   * Settings > Phone: present only on desktop builds that can supervise a
   * chat host. Browser development has none and shows the desktop-only state.
   */
  readonly phone?: PhoneAccessRuntime;
  /**
   * The pinned chat host's install: present on desktop builds (a build
   * without chat answers unsupported). Browser development has none, so no
   * install surface appears there.
   */
  readonly install?: ChatHostInstallRuntime;
  /** The chat-server choice: present on desktop builds only. */
  readonly server?: ChatServerRuntime;
}

/**
 * Browser development's Run item while the adapter runs a chat host. The
 * desktop's twin is its launch command; `terminal_session_create` can only
 * start a terminal, so a run Rust sends to Chat goes through here.
 */
export interface BrowserRunItemRuntime {
  /** Whether the adapter has a chat host installed; false when it cannot say. */
  chatHostInstalled(): Promise<boolean>;
  /** Runs the item where Rust resolves, or on `host` and with `pick` when a person chose. */
  launch(issueId: string, host?: string, pick?: LaunchPick): Promise<{ agent_run_id: string }>;
}

/** Platform-neutral boundary consumed by the shared Studio application. */
export interface StudioRuntime {
  readonly platform: StudioPlatform;
  readonly capabilities: RuntimeCapabilities;
  readonly appUpdates: AppUpdatesRuntime;
  readonly boardSharing?: BoardSharingRuntime;
  readonly readBoardSharingStatus?: () => Promise<BoardSharingStatus>;
  readonly chatMove?: ChatMoveRuntime;
  readonly t3WorktreeAdoption?: T3WorktreeAdoptionRuntime;
  /** The models each Mac can start an agent with; absent in browser development. */
  readonly launchOptions?: LaunchOptionsRuntime;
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
  attachmentUrl?(attachmentId: string): string;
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
  prepareBoardModuleFolder?(request: PrepareBoardModuleFolder): Promise<void>;
  pickFolder(): Promise<string | null>;
  /** Offered startup recovery; omitted runtimes require a normal restart. */
  readonly serviceRecovery?: "retry" | "restart";
  retryServices(): Promise<void>;
  /** Development T3 chat tabs; absent where the platform offers none. */
  readonly agentChat?: AgentChatRuntime;
  /** Ticketry's own phone app, set up on this Mac. Desktop only. */
  readonly phoneLink?: PhoneLinkRuntime;
  /** Browser development only: Run item through the adapter (D-9). */
  readonly browserRunItem?: BrowserRunItemRuntime;
  /** Re-read the current listener after background startup or a service failure. */
  plannerEndpoint?(): Promise<PlannerEndpoint | null>;
  startup(): RuntimeStartupConfiguration;
  subscribeServiceHealth(listener: ServiceHealthListener): () => void;
  subscribeUserNotices(listener: UserNoticeListener): () => void;
}
