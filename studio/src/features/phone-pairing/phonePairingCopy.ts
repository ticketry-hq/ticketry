import type { PhoneAddressCheck } from "../../runtime";

/**
 * Every sentence the Phone section shows. Host-state sentences are not here:
 * they come from agent-chat's chatTabStateView, so the panel and the chat tab
 * say the same thing (D-67). No sentence carries a pairing URL or token.
 */
export const PHONE_COPY = {
  heading: "Phone",
  lede: "Pair the T3 app on your phone with this Mac's chat host. Ticketry makes the code and lists the phones; you set up how the phone reaches this Mac.",
  /** The lede in an attached launch (Phase 6 D18): T3 Code pairs the phone. */
  ledeAttached: "Ticketry's chats run on your own T3 Code, so the T3 app on your phone pairs with it there.",
  desktopOnly: "Phone pairing needs the Ticketry desktop app.",
  chatNotBuilt: "Chat is not part of this build.",
  needsHost: "Pairing and paired phones appear when the chat host is running.",
  overviewFailed: "Phone settings could not be read.",
  retry: "Retry",
  checkAgain: "Check again",
  route: {
    heading: "Route",
    modeLabel: "How your phone reaches this Mac",
    addressMode: "Tailscale or another address",
    connectMode: "T3 Connect",
    field: "Phone address",
    placeholder: "https://your-mac.your-tailnet.ts.net",
    save: "Save",
    saving: "Saving…",
    savedNotChecked: "Saved. Checking resumes when the chat host is running.",
    checking: "Checking from this Mac…",
    reachesFollowUp: "Your phone must reach the same address, for example on the same tailnet.",
    couldNotCheck: "This Mac could not check this address. Check again.",
    unreadable: "The saved phone address could not be read. Enter it again.",
    saveFailed: "The address was not saved.",
    networkNote: "Ticketry does not change your network settings: you run these commands yourself.",
    showSteps: "Show setup steps",
    hideSteps: "Hide setup steps",
  },
  tailscale: {
    install: "Install Tailscale on this Mac and on your phone, and sign both in to the same tailnet.",
    serve: "Serve this Mac's chat host on your tailnet:",
    paste: "Enter https:// and this Mac's tailnet name above, then Save.",
    alternate: "If port 443 already serves another T3 server, use port 8443 instead and add :8443 to the address:",
    remove: "To stop serving it later:",
  },
  copy: {
    button: "Copy",
    copied: "Copied",
    announced: "Command copied",
    failed: "Could not copy. Select the command and copy it.",
  },
  connect: {
    checking: "Checking T3 Connect…",
    notChecked: "T3 Connect is checked when the chat host is running.",
    linked: "This chat host is linked to T3 Connect. If you linked it after the chat host started, restart the chat host.",
    notLinked: "This chat host is not linked to T3 Connect yet.",
    unreadable: "T3 Connect status could not be read.",
    login: "Sign in to T3 Connect:",
    link: "Link this chat host to T3 Connect:",
    restartStep: "Restart the chat host so the link takes effect:",
    approve: "Approve your phone with the code the T3 app shows:",
    push: "Push notifications reach your phone only through T3 Connect.",
    restart: "Restart chat host",
    restartConfirm: "Restart the chat host? Running chat turns and pending approvals end.",
    restartConfirmed: "Restart",
    keep: "Keep",
    restarted: "Chat host restarted.",
    noEffect: "The chat host is still not linked. If it was started by an earlier Ticketry launch, Restart does not restart T3: stop T3, then open Ticketry again.",
  },
  pair: {
    heading: "Pair a phone",
    show: "Show pairing code",
    helper: "Works once, for 5 minutes, with the T3 app.",
    making: "Making a code…",
    noAddress: "Save a phone address first.",
    edited: "Save the address first.",
    checking: "Checking the address…",
    notUsable: "This address does not lead to this Mac's chat host.",
    connectMode: "With T3 Connect, phones are approved by code; see the steps above.",
    scan: "Scan this with the T3 app on your phone: add a connection, then scan.",
    alt: "Pairing code for the T3 app. It works once and expires in 5 minutes.",
    expiresSoon: "Expires soon",
    cancel: "Cancel code",
    cannotConfirm: "Ticketry cannot confirm pairing right now. The code still works until it expires.",
    paired: "Phone paired.",
    expired: "This code expired. Show a new one when your phone is ready.",
    expiredUnconfirmed: "This code expired, and Ticketry could not confirm whether a phone paired with it. Check Paired phones below, or show a new code.",
    showNew: "Show a new code",
    withdrawnElsewhere: "This code was cancelled outside Ticketry.",
    tryAgain: "Try again",
  },
  devices: {
    heading: "Paired phones",
    empty: "No phones paired yet. Pairing codes appear above.",
    needsHost: "Paired phones appear when the chat host is running.",
    listFailed: "Paired phones could not be read.",
    revoke: "Revoke",
    revokeConfirm: "Revoke this phone? It will need a new code to connect again.",
    revoked: "Phone revoked.",
    alreadyRemoved: "This phone was already removed.",
    revokeFailed: "Could not revoke this phone.",
    footnote: "Phones added through T3 Connect are managed with",
    fallbackName: "Phone",
    never: "Never",
  },
} as const;

/** `Expires in 4:59` from whole seconds left. */
export function expiresInCopy(secondsLeft: number): string {
  const seconds = Math.max(0, secondsLeft);
  return `Expires in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** Announced at whole minutes left only. */
export function minutesLeftCopy(minutes: number): string {
  return minutes === 1 ? "1 minute left" : `${minutes} minutes left`;
}

export function compatibilityCopy(protocol: number, server: string): string {
  return `Needs a T3 app that speaks protocol ${protocol}, checked for T3 server ${server}. If the app says it is not supported by this server, or that it needs a newer server, the app and Ticketry's chat host are on different versions.`;
}

/** The verdict sentence for a check of the saved address. */
export function addressVerdictCopy(check: PhoneAddressCheck, expectedProtocol: number): string {
  switch (check.verdict) {
    case "reaches":
      return "This Mac reaches the chat host at this address.";
    case "otherServer":
      return "This address reaches a different T3 server, not this Mac's chat host.";
    case "notT3":
      return "This address answers, but not as a T3 server.";
    case "unreachable":
      return "This Mac could not reach this address. Phones on your tailnet may still connect: a Mac often cannot reach its own Tailscale name.";
    case "protocolDiffers":
      return `This address reaches a T3 server with a different protocol (${check.found}, needs ${expectedProtocol}).`;
  }
}

const INVALID_ADDRESS: Record<string, string> = {
  empty: "Enter the address your phone uses to reach this Mac.",
  scheme: "Use an address that starts with https:// or http://.",
  host: "This is not an address. Use a name such as your-mac.your-tailnet.ts.net.",
  loopback: "This address only works on this Mac. Use one your phone can reach, such as this Mac's tailnet name.",
  path: "Use the address alone, without a path, query or #fragment.",
};

export function invalidAddressCopy(why: string): string {
  return INVALID_ADDRESS[why] ?? INVALID_ADDRESS.host;
}

const NO_CHAT_HOST: Record<string, string> = {
  needsMacOS14: "Phone pairing needs macOS 14 or later, as the chat host does.",
  configInvalid: "The chat host settings could not be read, so it did not start. Fix them and restart Ticketry; the log names the problem.",
  dataDirNotOwned: "Another Ticketry is using this data folder, so this one does not run the chat host. Pair phones from that one.",
  stopping: "Ticketry is quitting.",
  // Phase 6 D18: in an attached launch the phone pairs with the user's own T3 Code.
  attached: "Your phone pairs with T3 Code itself. In T3 Code, open Settings > Sharing & access.",
};

/**
 * Why there is no chat host. `notConfigured` (and an unknown reason) is null:
 * the panel shows the chat tab's own host-off view for it.
 */
export function noChatHostCopy(reason: string): string | null {
  return NO_CHAT_HOST[reason] ?? null;
}

const FAILURES: Record<string, string> = {
  couldNotStart: "The T3 program could not be started. Check the chat host, then try again.",
  timedOut: "The T3 program did not answer in time. Try again.",
  failed: "The T3 program reported an error. Try again.",
  unreadable: "Ticketry could not read the T3 program's answer. Try again.",
  hostNotReady: "The chat host is not running. Try again when it is.",
  addressMissing: "Save a phone address first.",
  addressNotUsable: "This address does not lead to this Mac's chat host.",
  routeUnreadable: "The saved phone address could not be read. Enter it again.",
  routeNotSaved: "The address was not saved. Try again.",
  routeIsT3Connect: "With T3 Connect, phones are approved by code; see the steps above.",
  pairingCancelled: "The code was cancelled.",
  chatNotBuilt: "Chat is not part of this build.",
};

/** One sentence and a next step for any wire code, dotted ones included. */
export function phoneFailureCopy(code: string): string {
  const dot = code.indexOf(".");
  const head = dot === -1 ? code : code.slice(0, dot);
  const detail = dot === -1 ? "" : code.slice(dot + 1);
  if (head === "invalidAddress") return invalidAddressCopy(detail);
  if (head === "noChatHost") return noChatHostCopy(detail) ?? "The chat host is not set up on this Mac.";
  return FAILURES[head] ?? `Something went wrong (${code}). Try again.`;
}

/** The failure codes `phoneFailureCopy` knows; tests walk them. */
export const KNOWN_FAILURE_CODES = Object.keys(FAILURES);
