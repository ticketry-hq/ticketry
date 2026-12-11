import {
  type BoardJournalNotices,
  type BoardLinkReadiness,
  type BoardLinkRequirement,
  type BoardLeaveResult,
  type BoardPeerStatus,
  type BoardSharingRuntime,
  type BoardSharingStatus,
  type LaunchOnBoardMacAnswer,
} from "./boardSharing";
import type { DesktopInvoke, DesktopRuntimeListen } from "./desktopRuntime";

function parseLaunchAnswer(value: unknown): LaunchOnBoardMacAnswer {
  if (value && typeof value === "object" && "kind" in value) {
    if (value.kind === "launched" && "runId" in value && typeof value.runId === "string"
      && value.runId.trim() && "host" in value && (value.host === "terminal" || value.host === "t3_thread")) {
      return { kind: value.kind, runId: value.runId, host: value.host };
    }
    if (value.kind === "refused" && "code" in value && typeof value.code === "string" && value.code.trim()
      && "macName" in value && typeof value.macName === "string" && value.macName.trim()) {
      return { kind: value.kind, code: value.code, macName: value.macName };
    }
  }
  throw new Error("Ticketry returned an unreadable Board launch result.");
}

const requirements: ReadonlySet<BoardLinkRequirement> = new Set([
  "my-t3-code", "linked-environments", "outbound-full-access", "inbound-full-access",
  "preview-tunnel", "pairing-permissions",
]);

function isRequirements(value: unknown): value is BoardLinkRequirement[] {
  return Array.isArray(value) && value.every((item) => requirements.has(item));
}

function isReadiness(value: unknown): value is BoardLinkReadiness {
  if (!value || typeof value !== "object" || !("kind" in value)) return false;
  if (value.kind === "available") {
    return "macs" in value && Array.isArray(value.macs) && value.macs.every((mac) =>
      mac && typeof mac.linkId === "string" && typeof mac.name === "string"
      && (mac.boardMacId === undefined || typeof mac.boardMacId === "string")
      && ["unchecked", "reachable", "unreachable", "sharing-off"].includes(mac.board)
      && (mac.checkedOnMac === undefined || typeof mac.checkedOnMac === "boolean")
      && isRequirements(mac.missing),
    ) && "localMissing" in value && isRequirements(value.localMissing)
      && "activationReady" in value && typeof value.activationReady === "boolean";
  }
  return value.kind === "unavailable" || value.kind === "unsupported" || value.kind === "not-my-t3-code";
}

function isPeerStatuses(value: unknown): value is Record<string, BoardPeerStatus> {
  return Boolean(value && typeof value === "object" && !Array.isArray(value)
    && Object.values(value).every((peer) => {
      if (!peer || typeof peer !== "object") return false;
      switch (peer.kind) {
        case "in-step":
        case "unreachable":
          return peer.acceptsRemoteLaunches === undefined || typeof peer.acceptsRemoteLaunches === "boolean";
        case "version":
          return typeof peer.updateMacName === "string" && peer.updateMacName.length > 0;
        case "unqualified":
        case "protected":
          return true;
        default:
          return false;
      }
    }));
}

function isJournal(value: unknown): value is BoardJournalNotices {
  if (!value || typeof value !== "object" || !("historyKeptFor" in value)) return false;
  const { historyKeptFor } = value;
  if (!Array.isArray(historyKeptFor) || !historyKeptFor.every((kept) => kept && typeof kept === "object"
    && typeof kept.macId === "string" && kept.macId.length > 0
    && ["catching-up", "joining", "removed"].includes(kept.reason))) return false;
  if (!("join" in value) || value.join === undefined) return true;
  const join = value.join;
  return Boolean(join && typeof join === "object" && "sourceMacId" in join && typeof join.sourceMacId === "string"
    && join.sourceMacId.length > 0 && "state" in join && (join.state === "finishing" || join.state === "expired"));
}

export function desktopBoardSharing(invoke: DesktopInvoke, listen?: DesktopRuntimeListen) {
  const call: DesktopInvoke = async (command, args) => {
    try {
      return await invoke(command, args);
    } catch (error) {
      throw typeof error === "string" ? new Error(error) : error;
    }
  };
  const read = async (includeReadiness: boolean): Promise<BoardSharingStatus> => {
    const value = await call<Partial<BoardSharingStatus> | null>("desktop_board_sharing_status", { includeReadiness });
    if (!value || typeof value.enabled !== "boolean" || !isReadiness(value.readiness) || !isPeerStatuses(value.peers)
      || (value.localMacId !== undefined && typeof value.localMacId !== "string")
      || (value.needsFreshEnrollment !== undefined && typeof value.needsFreshEnrollment !== "boolean")
      || (value.leaveNumberReturn !== undefined && value.leaveNumberReturn !== "returned" && value.leaveNumberReturn !== "unconfirmed")
      || (value.journal !== undefined && !isJournal(value.journal))
      || value.enabled !== Boolean(value.localMacId)
      || !Array.isArray(value.departedMacIds)
      || !value.departedMacIds.every((id) => typeof id === "string")) {
      throw new Error("Ticketry returned unreadable Board sharing status.");
    }
    return {
      enabled: value.enabled,
      localMacId: value.localMacId,
      needsFreshEnrollment: value.needsFreshEnrollment,
      departedMacIds: value.departedMacIds,
      leaveNumberReturn: value.leaveNumberReturn,
      readiness: value.readiness,
      peers: value.peers,
      ...(value.journal ? { journal: value.journal } : {}),
    };
  };

  const membershipRefreshers = new Set<() => void>();
  const subscribeToMembershipRefresh = (refresh: () => void) => {
    membershipRefreshers.add(refresh);
    return () => { membershipRefreshers.delete(refresh); };
  };
  const boardSharing: BoardSharingRuntime = {
    subscribe(listener) {
      let active = true;
      let version = 0;
      const refresh = () => {
        const requested = ++version;
        void read(false).then(
          (status) => { if (active && version === requested) listener(status); },
          () => {},
        );
      };
      const stopMembershipRefresh = subscribeToMembershipRefresh(refresh);
      const events = ["desktop-service-health", "desktop-board-membership-changed"] as const;
      const subscriptions = listen ? events.map((event) => listen(event, refresh)) : [];
      void Promise.allSettled(subscriptions).then(() => { if (active) refresh(); });
      return () => {
        active = false;
        stopMembershipRefresh();
        for (const subscription of subscriptions) void subscription.then((stop) => stop(), () => {});
      };
    },
    activate: (name, acceptsRemoteLaunches) =>
      call("desktop_activate_board_sharing", { name, acceptsRemoteLaunches }),
    refresh: () => { for (const refresh of membershipRefreshers) refresh(); },
    launchOnMac: async (request) => parseLaunchAnswer(await call<unknown>("desktop_launch_on_board_mac", { ...request })),
    leave: async (retryNumberReturn) => {
      const result = await call<BoardLeaveResult>("desktop_leave_board", retryNumberReturn ? { retryNumberReturn } : undefined);
      if (result?.numberReturn === "returned" || result?.numberReturn === "not-connected"
        || result?.numberReturn === "unconfirmed") return result;
      throw new Error("Ticketry returned an unreadable Board leave result.");
    },
    previewJoin: (linkId) => call("desktop_board_join_preview", { linkId }),
    join: (linkId, person, acceptsRemoteLaunches, sourceMacId) =>
      call("desktop_board_join", { linkId, sourceMacId, person, acceptsRemoteLaunches }),
  };
  return { boardSharing, readBoardSharingStatus: () => read(true), subscribeToMembershipRefresh };
}
