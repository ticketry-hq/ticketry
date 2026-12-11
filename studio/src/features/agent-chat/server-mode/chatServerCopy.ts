import type {
  ChatServerBlocking,
  ChatServerMode,
  ChatServerRefusal,
  ChatServerRefusalCode,
} from "../../../runtime/chatServerPayload";

// Settings > Conversations "Chat server": every sentence the block shows,
// as written in the Phase 6 plan's section 8.

export const CHAT_SERVER_LABEL = "Chat server";

export const CHAT_SERVER_OPTIONS: readonly { readonly value: ChatServerMode; readonly label: string }[] = [
  { value: "builtIn", label: "Built into Ticketry" },
  { value: "attached", label: "My T3 Code" },
];

/** The Reading sentence waits this long, so a quick read never flashes it. */
export const READING_DELAY_MS = 1000;
/** The saving note waits this long, like the default-host control. */
export const SAVING_DELAY_MS = 300;

export const SERVER_COPY = {
  reading: "Checking the chat server…",
  browser: "Choosing a chat server needs the desktop app.",
  saving: "Saving…",
  connectSteps: [
    "Open T3 Code.",
    "Under Settings > Sharing & access > Authorized clients, choose Create link, name it Ticketry, and leave the permissions on.",
    "Paste the link here within 5 minutes.",
  ],
  pairingLink: "Pairing link",
  connect: "Connect",
  connecting: "Connecting…",
  connectingSentence: "Connecting to T3 Code…",
  builtInAfterRestart: "Restart Ticketry to go back to the built-in server.",
  /** A Chat launch refused while the saved mode differs from the launch mode (plan D17). */
  switchPending: "Restart Ticketry to finish switching chat servers.",
  notRunning: "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.",
  serverChanged:
    "A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link.",
  signInExpired: "T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link.",
  checkAgain: "Check again",
  checking: "Checking…",
  disconnect: "Disconnect",
  keep: "Keep",
  disconnectQuestion: "Disconnect Ticketry from your T3 Code? Chats stop using it until you connect again.",
  disconnectedTidied:
    "Disconnected. Remove 'Ticketry' under Authorized clients in T3 Code to revoke its access.",
  disconnectedUntidied:
    "Disconnected. T3 Code was not running, so nothing was tidied there. In T3 Code remove 'Ticketry' and any 'ticketry-chat-…' under Authorized clients.",
  missingScopesNext: "Create a new link with all permissions on.",
  retry: "Retry",
  commandFailed: "The chat server did not answer. Try again.",
} as const;

/** The link shape shown when a paste is not a pairing link (a placeholder, never a real link). */
export const PAIRING_LINK_SHAPE = "http://…/pair#token=…";

/** The development endpoint file's environment setting (ticketry-chat-host's DEV_ENDPOINT_VARIABLE). */
const DEV_ENDPOINT_VARIABLE = "TICKETRY_AGENT_CHAT_DEV";

/** Who set the mode instead of the saved choice: the setting's name, or the file it names. */
export function overriddenByText(setting: string): { readonly lead: string; readonly code: string | null } {
  if (setting === DEV_ENDPOINT_VARIABLE) return { lead: "Set by the development endpoint file", code: null };
  return { lead: "Set by", code: setting };
}

export function connectedAwaitingRestart(version: string): string {
  return `Connected to T3 Code ${version}. Restart Ticketry to start using it.`;
}

export function connectedInUse(version: string): string {
  return `Chats run on your T3 Code server (T3 Code ${version}).`;
}

export function testedWith(pinVersion: string): string {
  return `Ticketry was tested with T3 Code ${pinVersion}.`;
}

const EXPIRY_DATE = new Intl.DateTimeFormat(undefined, { year: "numeric", month: "long", day: "numeric" });

export function signInEnds(expiresAt: string): string {
  return `Ticketry's sign-in ends on ${EXPIRY_DATE.format(new Date(expiresAt))}. Paste a new pairing link before then.`;
}

/** The workBlocks sentence; null when neither count is above zero (the Rust sentence is shown then). */
export function blockingSentence(blocking: ChatServerBlocking | undefined): string | null {
  if (!blocking) return null;
  if (blocking.liveRuns === 1) return "End the live chat on this device first.";
  if (blocking.liveRuns > 1) return `End your ${blocking.liveRuns} live chats first.`;
  if (blocking.pendingCleanups > 0) {
    return `Ticketry is still tidying up ${blocking.pendingCleanups} ended chats on this server. Try again in a minute.`;
  }
  return null;
}

/** Section 8's own sentences, keyed by code; the rest show the desktop's sentence. */
const OWN_SENTENCE: Partial<Record<ChatServerRefusalCode, string>> = {
  noPort:
    "This link has no port number. In T3 Code, create the link while it is set to this Mac only, then paste it here.",
  linkExpiredOrUsed: "That link has expired or was already used. Create a new one in T3 Code.",
  notAnswering: "T3 Code is not answering on this Mac. Open T3 Code, then try again.",
};

/** A refusal as one sentence, or the not-a-pairing-link pair (sentence plus the link's shape). */
export interface RefusalText {
  readonly text: string;
  /** Shown in code type after `text`, then a full stop. */
  readonly shape: string | null;
}

export function refusalText(refusal: ChatServerRefusal): RefusalText {
  const plain = (text: string): RefusalText => ({ text, shape: null });
  switch (refusal.refused) {
    case "notAPairingLink":
      return { text: "That is not a T3 Code pairing link. It looks like", shape: PAIRING_LINK_SHAPE };
    case "workBlocks":
      return plain(blockingSentence(refusal.blocking) ?? refusal.message ?? SERVER_COPY.commandFailed);
    case "missingScopes": {
      const message = refusal.message ?? "The link is missing permissions.";
      return plain(message.includes(SERVER_COPY.missingScopesNext)
        ? message
        : `${message} ${SERVER_COPY.missingScopesNext}`);
    }
    default:
      return plain(OWN_SENTENCE[refusal.refused] ?? refusal.message ?? SERVER_COPY.commandFailed);
  }
}

/** The refusal as plain text (a live region, a test). */
export function refusalSentence(refusal: ChatServerRefusal): string {
  const { text, shape } = refusalText(refusal);
  return shape ? `${text} ${shape}.` : text;
}

/** Refusals about the pasted link itself: focus returns to the field. */
export const LINK_REFUSALS: ReadonlySet<ChatServerRefusalCode> = new Set<ChatServerRefusalCode>([
  "notAPairingLink", "noPort", "linkExpiredOrUsed", "missingScopes",
]);

/** Refusals after which the link is spent or useless, so the field is cleared for a new one. */
export const SPENT_LINK_REFUSALS: ReadonlySet<ChatServerRefusalCode> = new Set<ChatServerRefusalCode>([
  "linkExpiredOrUsed", "missingScopes",
]);
