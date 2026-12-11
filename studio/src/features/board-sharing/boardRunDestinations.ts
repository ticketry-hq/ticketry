import { useQuery } from "@apollo/client/react";
import { useCallback } from "react";

import { studioRuntime } from "../../runtime";
import type { BoardSharingStatus } from "../../runtime/boardSharing";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../shared/apollo/client";
import { boardRunAvailability, type BoardRunAvailability, type BoardRunFolder } from "./boardRunAvailability";
import { useBoardSharingStatus } from "./boardSharingState";
import { LoadBoardModuleRepositoriesDocument } from "./generated/boardModuleRepository.documents";
import { useBoardMacs } from "./useBoardMacs";

export interface BoardRunDestination {
  readonly macId: string;
  readonly name: string;
  readonly identitySuffix?: string;
}

export function boardRunDestinationLabel({ name, identitySuffix }: BoardRunDestination): string {
  return identitySuffix ? `${name} · ${identitySuffix}` : name;
}

/** One "Run on <Mac>" row: every other Board Mac, chosen only when eligible. */
export interface BoardRunChoice extends BoardRunDestination {
  readonly availability: BoardRunAvailability;
}

/**
 * Every other active Board Mac. The roster is the source; Macs the T3 link
 * reports with a Board identity are added so a roster read that has not
 * answered yet hides nothing this Mac already knows.
 */
export function otherBoardMacs(
  state: BoardSharingStatus,
  roster: readonly { id: string; name: string }[],
): BoardRunDestination[] {
  const linked = state.readiness.kind === "available" ? state.readiness.macs : [];
  const departed = new Set(state.departedMacIds ?? []);
  const macs = new Map<string, string>();
  for (const mac of roster) macs.set(mac.id, mac.name);
  for (const mac of linked) if (mac.boardMacId && !macs.has(mac.boardMacId)) macs.set(mac.boardMacId, mac.name);
  const active = [...macs].filter(([macId]) => macId !== state.localMacId && !departed.has(macId));
  const idsByName = new Map<string, string[]>();
  for (const [macId, name] of active) {
    const ids = idsByName.get(name);
    if (ids) ids.push(macId);
    else idsByName.set(name, [macId]);
  }
  return active.map(([macId, name]) => {
    const sameName = idsByName.get(name) ?? [];
    if (sameName.length < 2) return { macId, name };
    const suffix = macId.slice(-8);
    const collision = sameName.some((id) => id !== macId && id.slice(-8) === suffix);
    return { macId, name, identitySuffix: collision ? macId : suffix };
  });
}

export function useBoardRunDestinations(moduleId: string | null): {
  readonly choices: readonly BoardRunChoice[];
  /** Read the Module folders again, as when the menu opens. */
  readonly refresh: () => void;
} {
  const runtime = studioRuntime().boardSharing;
  const state = useBoardSharingStatus();
  const sharing = Boolean(runtime?.launchOnMac && state.enabled);
  const roster = useBoardMacs(sharing);
  const macs = sharing ? otherBoardMacs(state, roster.data?.boardMacs.nodes ?? []) : [];
  const skip = !moduleId || macs.length === 0;
  const folders = useQuery(LoadBoardModuleRepositoriesDocument, {
    client: studioApolloClient(),
    variables: { module: compactWorktrackerId(moduleId ?? "") },
    skip,
    fetchPolicy: "cache-and-network",
  });
  const { refetch } = folders;
  const refresh = useCallback(() => {
    if (!skip) void refetch().catch(() => {});
  }, [refetch, skip]);
  const present = folders.data
    ? new Set(folders.data.boardModuleFolderPresence.nodes.map((folder) => folder.boardMacId))
    : null;
  const linked = state.readiness.kind === "available" ? state.readiness.macs : [];
  const choices = macs.map((mac): BoardRunChoice => {
    const folder: BoardRunFolder = !moduleId ? "no-module"
      : present ? (present.has(mac.macId) ? "present" : "absent")
      : folders.error ? "failed" : "loading";
    return {
      ...mac,
      availability: boardRunAvailability({
        name: boardRunDestinationLabel(mac),
        peer: state.peers[mac.macId],
        linkMissing: linked.find((link) => link.boardMacId === mac.macId)?.missing ?? [],
        boardLinkRunning: state.readiness.kind === "available",
        folder,
      }),
    };
  });
  return { choices, refresh };
}
