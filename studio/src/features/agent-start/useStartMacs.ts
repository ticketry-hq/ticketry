import { useMemo } from "react";
import type { MacLaunchOptions } from "../../runtime/launchOptions";
import {
  boardRunDestinationLabel,
  useBoardRunDestinations,
  type BoardRunChoice,
} from "../board-sharing/boardRunDestinations";
import { useBoardSharingStatus } from "../board-sharing/boardSharingState";
import { useProviderCapabilitiesQuery } from "../workflows";
import { catalogueAccounts, type StartMac } from "./startModel";
import { silentMacReason } from "./silentMacReason";
import { useStartOptions } from "./startOptions";

const THIS_MAC = "This Mac";

function otherMac(
  choice: BoardRunChoice, answer: MacLaunchOptions | undefined, asked: { offered: boolean; failed: boolean; loading: boolean },
): StartMac {
  const name = boardRunDestinationLabel(choice);
  const mac = {
    macId: choice.macId, name, isLocal: false,
    destination: {
      macId: choice.macId, name: choice.name,
      ...(choice.identitySuffix ? { identitySuffix: choice.identitySuffix } : {}),
    },
  } as const;
  if (choice.availability.kind === "blocked") {
    const { reason, tone } = choice.availability;
    return {
      // What it can run is still known when a run cannot be sent there now.
      ...mac, models: answer?.reachable ? "known" : "unknown", accounts: answer?.accounts ?? [],
      blocked: { reason, waiting: tone === "checking" },
    };
  }
  if (!asked.offered) return { ...mac, models: "unknown", accounts: [], blocked: null };
  if (answer?.reachable) return { ...mac, models: "known", accounts: answer.accounts, blocked: null };
  if (asked.loading || (!answer && !asked.failed)) return { ...mac, models: "loading", accounts: [], blocked: null };
  return {
    ...mac, models: "unknown", accounts: [],
    blocked: { reason: silentMacReason(name, asked.failed ? null : answer?.unanswered), waiting: false },
  };
}

/** This Mac first, then every other Mac on the Board. */
export function useStartMacs(moduleId: string | null): {
  readonly macs: readonly StartMac[];
  readonly refreshFolders: () => void;
} {
  const { options, offered, failed, loading } = useStartOptions();
  const board = useBoardRunDestinations(moduleId);
  const localMacId = useBoardSharingStatus().localMacId ?? null;
  const capabilities = useProviderCapabilitiesQuery().data;
  const local = options?.macs.find((mac) => mac.isLocal);
  const fromCatalogue = useMemo(() => catalogueAccounts(capabilities ?? []), [capabilities]);
  const thisMac: StartMac = {
    macId: local?.macId ?? localMacId,
    name: local?.name || THIS_MAC,
    isLocal: true,
    blocked: null,
    ...(local?.reachable
      ? { models: "known", accounts: local.accounts }
      : { models: "catalogue", accounts: fromCatalogue }),
  };
  const others = board.choices.map((choice) => otherMac(
    choice, options?.macs.find((mac) => !mac.isLocal && mac.macId === choice.macId), { offered, failed, loading },
  ));
  return { macs: [thisMac, ...others], refreshFolders: board.refresh };
}
