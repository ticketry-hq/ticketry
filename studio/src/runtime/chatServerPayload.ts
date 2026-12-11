// The chat-server choice (Phase 6 S6) as the desktop's `agent_chat_server_*`
// commands answer it: camelCase, with no sign-in, link or code in any field.

import type { ChatHostStatus } from "./contract";

/** Which T3 server chats use: Ticketry's own, or the person's own T3 Code. */
export type ChatServerMode = "builtIn" | "attached";

/** Chat work that refuses a switch, a Disconnect or another server (D17). */
export interface ChatServerBlocking {
  readonly liveRuns: number;
  readonly pendingCleanups: number;
}

/** What may be shown about the saved connection to the person's T3 Code. */
export interface ChatServerConnection {
  readonly serverVersion: string;
  readonly protocol: number;
  /** ISO 8601; the sign-in stops working then. */
  readonly expiresAt: string;
}

export interface ChatDevice {
  readonly kind: ChatServerMode;
  readonly environmentId: string | null;
  readonly status: ChatHostStatus;
  readonly connection: ChatServerConnection | null;
}

export interface ChatServerState {
  readonly environments?: readonly ChatDevice[];
  readonly defaultChatDevice?: ChatServerMode;
  readonly defaultEnvironmentId?: string | null;
  /** The mode saved for the next start. */
  readonly savedMode: ChatServerMode;
  /** The mode this launch runs on; fixed until restart. */
  readonly launchMode: ChatServerMode;
  readonly connection: ChatServerConnection | null;
  readonly hostStatus: ChatHostStatus;
  readonly blocking: ChatServerBlocking;
  /** The environment setting that overrode the saved mode, if one did. */
  readonly overriddenBy: string | null;
}

/** Why a chat-server command did not act. */
export type ChatServerRefusalCode =
  | "unsupported"
  | "notStarted"
  | "notConnected"
  | "builtInEnvironment"
  | "environmentRequired"
  | "storage"
  | "workBlocks"
  | "notAPairingLink"
  | "noPort"
  | "notAnswering"
  | "notT3"
  | "protocolDiffers"
  | "linkExpiredOrUsed"
  | "exchangeFailed"
  | "missingScopes";

export interface ChatServerRefusal {
  readonly refused: ChatServerRefusalCode;
  /** The sentence to show; absent only for `unsupported`. */
  readonly message?: string;
  readonly blocking?: ChatServerBlocking;
}

/** Disconnect's answer: the state after, and whether this install's run servers were removed. */
export interface ChatServerDisconnected {
  readonly server: ChatServerState;
  readonly removedRunServers: boolean;
}

export type ChatServerAnswer = ChatServerState | ChatServerRefusal;
export type ChatServerDisconnectAnswer = ChatServerDisconnected | ChatServerRefusal;
