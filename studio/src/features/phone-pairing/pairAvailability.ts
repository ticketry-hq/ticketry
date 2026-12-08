import type { PhoneOverview } from "../../runtime";
import { PHONE_COPY } from "./phonePairingCopy";

/**
 * Why Show pairing code cannot be pressed now, or null when it can. The
 * desktop checks the address again before it makes a code, so an
 * Unreachable verdict (or a check that could not run) leaves it enabled.
 */
export function pairBlockedReason(
  overview: PhoneOverview,
  { draftEdited, checking }: { draftEdited: boolean; checking: boolean },
): string | null {
  const route = overview.route;
  if (route.kind === "t3Connect") return PHONE_COPY.pair.connectMode;
  if (route.kind === "notSet" || overview.routeError) return PHONE_COPY.pair.noAddress;
  if (draftEdited) return PHONE_COPY.pair.edited;
  if (checking) return PHONE_COPY.pair.checking;
  const verdict = overview.addressCheck?.verdict;
  if (verdict === "otherServer" || verdict === "notT3" || verdict === "protocolDiffers") {
    return PHONE_COPY.pair.notUsable;
  }
  return null;
}
