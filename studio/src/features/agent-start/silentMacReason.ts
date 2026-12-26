import type { SilentApp } from "../../runtime/launchOptions";

/** Why a Mac cannot be picked when it gave no list of models. */
export function silentMacReason(name: string, silent: SilentApp | null | undefined): string {
  switch (silent) {
    case "ticketry": return `Ticketry on ${name} isn’t answering. Check that it’s open there.`;
    case "t3Code": return `T3 Code on ${name} isn’t answering.`;
    case "thisMac": return "T3 Code on this Mac isn’t answering.";
    default: return `Ticketry couldn’t check ${name}.`;
  }
}
