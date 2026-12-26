import type { LaunchPick } from "./launchOptions";
export type BoardPersonChoice =
  | { kind: "existing"; id: string }
  | { kind: "new"; name: string };

export type BoardLinkRequirement =
  | "my-t3-code"
  | "linked-environments"
  | "outbound-full-access"
  | "inbound-full-access"
  | "preview-tunnel"
  | "pairing-permissions";

export type BoardPeerStatus =
  | { kind: "in-step"; acceptsRemoteLaunches?: boolean }
  | { kind: "unreachable"; acceptsRemoteLaunches?: boolean }
  | { kind: "version"; updateMacName: string }
  | { kind: "unqualified" }
  /** Sync with this Mac stopped because it sent a change to deleted work this Mac already reclaimed. */
  | { kind: "protected" };

/** The board journal's join and history facts for this Mac. */
export interface BoardJournalNotices {
  /** This Mac's own join while it is unfinished or after it expired. */
  readonly join?: { readonly sourceMacId: string; readonly state: "finishing" | "expired" };
  /** Board Macs whose history this Mac keeps until they catch up, join or leave. */
  /** Macs this Mac keeps board history for, and why. */
  readonly historyKeptFor: readonly { macId: string; reason: "catching-up" | "joining" | "removed" }[];
}

export interface BoardLinkedMac {
  readonly linkId: string;
  readonly name: string;
  readonly boardMacId?: string;
  readonly missing: readonly BoardLinkRequirement[];
  readonly board: "reachable" | "unreachable" | "sharing-off" | "unchecked";
  /** True when that Mac reported its link back to this Mac and its preview tunnel. */
  readonly checkedOnMac?: boolean;
}

export type BoardLinkReadiness =
  | { kind: "unavailable" }
  | { kind: "unsupported" }
  | { kind: "not-my-t3-code" }
  | { kind: "available"; macs: readonly BoardLinkedMac[]; localMissing?: readonly BoardLinkRequirement[]; activationReady?: boolean };

export interface BoardSharingStatus {
  readonly enabled: boolean;
  readonly localMacId?: string;
  readonly needsFreshEnrollment?: boolean;
  readonly departedMacIds?: readonly string[];
  readonly leaveNumberReturn?: "returned" | "unconfirmed";
  readonly readiness: BoardLinkReadiness;
  readonly peers: Readonly<Record<string, BoardPeerStatus>>;
  readonly journal?: BoardJournalNotices;
}

export interface BoardJoinPreview {
  readonly sourceMacId?: string;
  readonly people: ReadonlyArray<{ id: string; name: string }>;
}

export interface BoardJoinResult {
  readonly backupPath: string;
}

export interface BoardLeaveResult {
  readonly numberReturn: "returned" | "not-connected" | "unconfirmed";
}

export interface LaunchOnBoardMacRequest extends LaunchPick {
  readonly boardMacId: string;
  readonly issueId: string;
  readonly requestId: string;
}

export type LaunchOnBoardMacAnswer =
  | { readonly kind: "launched"; readonly runId: string; readonly host: "terminal" | "t3_thread" }
  | { readonly kind: "refused"; readonly code: string; readonly macName: string };

export interface BoardSharingRuntime {
  launchOnMac?(request: LaunchOnBoardMacRequest): Promise<LaunchOnBoardMacAnswer>;
  subscribe?(listener: (state: BoardSharingStatus) => void): () => void;
  activate?(name: string, acceptsRemoteLaunches?: boolean): Promise<void>;
  previewJoin?(linkId: string): Promise<BoardJoinPreview>;
  join?(linkId: string, person: BoardPersonChoice, acceptsRemoteLaunches?: boolean, sourceMacId?: string): Promise<BoardJoinResult>;
  leave?(retryNumberReturn?: true): Promise<BoardLeaveResult | void>;
  /** Read the sharing status again, as after a board membership change. */
  refresh?(): void;
}

export const unavailableBoardSharing: BoardSharingStatus = {
  enabled: false,
  readiness: { kind: "unavailable" },
  peers: {},
};
