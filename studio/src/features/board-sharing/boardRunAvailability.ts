import type { BoardLinkRequirement, BoardPeerStatus } from "../../runtime/boardSharing";
import { boardLinkRequirementText } from "./boardLinkRequirementText";
import { protectedText } from "./boardSyncNoticeText";

/** What this Mac knows about whether another Board Mac holds the ticket's Module folder. */
export type BoardRunFolder = "present" | "absent" | "loading" | "failed" | "no-module";

export interface BoardRunFacts {
  /** The other Mac's Board name. */
  readonly name: string;
  /** Its last published sync status; absent until this Mac has read one. */
  readonly peer: BoardPeerStatus | undefined;
  /** T3 Code link fixes this Mac reports for it, if any. */
  readonly linkMissing: readonly BoardLinkRequirement[];
  /** This Mac's Board link is running (its linked T3 Code peers are known). */
  readonly boardLinkRunning: boolean;
  readonly folder: BoardRunFolder;
}

/**
 * Whether "Run on <Mac>" can be chosen now. A blocked row carries exactly one
 * reason that names the fix and the Mac where it is made. "checking" is a wait,
 * "attention" needs the person.
 */
export type BoardRunAvailability =
  | { readonly kind: "eligible" }
  | { readonly kind: "blocked"; readonly tone: "checking" | "attention"; readonly reason: string };

const blocked = (tone: "checking" | "attention", reason: string): BoardRunAvailability =>
  ({ kind: "blocked", tone, reason });

/**
 * First matching condition wins: reachability (consent is only last-known
 * while a Mac is away), then the T3 link, then launch consent (off by
 * default), then the Module folder.
 */
export function boardRunAvailability(facts: BoardRunFacts): BoardRunAvailability {
  const { name, peer } = facts;
  if (!peer) return blocked("checking", `Checking ${name}…`);
  switch (peer.kind) {
    case "unreachable":
      return blocked("attention", facts.boardLinkRunning
        ? `${name} is unreachable. Check that Ticketry is running there.`
        : `Can’t reach ${name}. Check that Ticketry is running there and that this Mac’s default chat device is My T3 Code (Conversations → Chat devices).`);
    case "version":
      return blocked("attention", `Board sync is paused. Update Ticketry on ${peer.updateMacName}.`);
    case "unqualified":
      return blocked("attention", `Restore the full-access link to ${name} in T3 Code.`);
    case "protected":
      return blocked("attention", protectedText(name));
    case "in-step":
      break;
  }
  const missing = facts.linkMissing[0];
  if (missing) return blocked("attention", boardLinkRequirementText(missing, name));
  if (peer.acceptsRemoteLaunches === false) {
    return blocked("attention", `${name} doesn’t accept launches. Turn on Accept launches from other machines in Settings on ${name}.`);
  }
  if (peer.acceptsRemoteLaunches !== true) {
    return blocked("checking", `Waiting for ${name} to report whether it accepts launches.`);
  }
  switch (facts.folder) {
    case "no-module":
      return blocked("attention", `Put this ticket in a Module to run it on ${name}.`);
    case "loading":
      return blocked("checking", `Checking ${name}…`);
    case "failed":
      return blocked("attention", `Couldn’t check ${name}’s Module folders. Open this menu again to retry.`);
    case "absent":
      return blocked("attention", `No folder for this Module on ${name}. Choose one in Module Manager on ${name}.`);
    case "present":
      return { kind: "eligible" };
  }
}
