import type { PhoneLinkDevice } from "../../runtime";
import { parsedDate, relativeTime, shortDate } from "../../shared/utilities/relativeDate";

/** Every sentence of the Mac's setting for Ticketry's own phone app. */
export const PHONE_LINK_COPY = {
  heading: "Ticketry on your phone and iPad",
  lede: "See your tickets, start work and answer agents from the Ticketry app on your iPhone or iPad. Everything still runs on this Mac.",
  otherApp: "This is Ticketry's own app. The T3 Code app pairs separately, further down.",
  switch: "Let the Ticketry phone app connect to this Mac",
  warning: "A paired phone can direct agents that run commands on this Mac. Pair only phones you trust.",
  reading: "Reading the phone settings…",
  readFailed: "The phone settings could not be read.",
  saving: "Saving…",
  switchFailed: "The switch could not be changed.",
  off: "Off. No phone can connect.",
  on: "On. Paired phones can connect.",
  starting: "Turning on…",
  notListening: "On, but phones cannot connect.",
  retry: "Retry",
  add: {
    heading: "Add a phone",
    button: "Add phone",
    helper: "Shows a code to type into the Ticketry app on your phone.",
    making: "Making a code…",
    failed: "No code could be made.",
    instruction: "Type this code in the Ticketry app on your phone",
    copyCode: "Copy code",
    copied: "Copied",
    copyFailed: "Could not copy. Type the code instead.",
    onceOnly: "It works once.",
    expiresSoon: "Expires soon",
    address: "Address to type",
    hereLabel: "In the phone app on this Mac",
    awayLabel: "On a phone away from this Mac",
    done: "Close",
    expired: "The code expired before a phone used it.",
    showNew: "Show a new code",
  },
  away: {
    install: "Install Tailscale on this Mac and on the phone, and sign both in to the same account.",
    serve: "Run this in Terminal on this Mac. Ticketry never changes your network settings itself:",
    notFound: "If Terminal cannot find tailscale, start the command with this instead:",
    use: "On the phone, type https:// and this Mac's Tailscale name, then the port. For example:",
    stop: "To stop it later:",
  },
  devices: {
    heading: "Phones paired with Ticketry",
    empty: "No phone is paired yet.",
    remove: "Remove",
    confirm: "Remove this phone? It disconnects at once and needs a new code to pair again.",
    removed: "Phone removed.",
    removeFailed: "The phone could not be removed.",
  },
} as const;

export function pairedWithCopy(name: string): string {
  return `Paired with ${name}.`;
}

/** `Paired 8 Dec · Last seen 2 hours ago`. */
export function deviceDetail(device: PhoneLinkDevice, now = new Date()): string {
  const paired = parsedDate(device.pairedAt);
  const seen = parsedDate(device.lastSeenAt);
  return [
    paired ? `Paired ${shortDate(paired, now)}` : null,
    seen ? `Last seen ${relativeTime(seen, now)}` : "Not used yet",
  ].filter(Boolean).join(" · ");
}
