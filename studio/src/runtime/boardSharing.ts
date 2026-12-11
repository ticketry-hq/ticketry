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
  | { kind: "unqualified" };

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

export interface LaunchOnBoardMacRequest {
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
