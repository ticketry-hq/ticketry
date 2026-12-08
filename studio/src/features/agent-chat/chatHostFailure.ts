import type { ChatHostStatus } from "../../runtime";
import { CHAT_HOST_SERVER_CHANGED, CHAT_HOST_SIGN_IN_EXPIRED } from "../../runtime/chatHostStatusPayload";

/**
 * What a failed chat host tells the person: what failed and why in plain
 * words, the next step, and whether Retry can help. The reasons are the
 * supervisor's wire codes (`host_status.rs`); `restartRefused` is this page's
 * own, for a Retry the desktop refused. Copy for the chat host Ticketry
 * installs never names an environment variable (D-51); only a T3 build from
 * an external source (TICKETRY_T3_EXECUTABLE or the development endpoint
 * file) keeps the text that names it. An attached launch (the person's own
 * T3 Code) names T3 Code, and nothing there offers a restart: Ticketry never
 * restarts the person's server.
 */
export interface ChatHostFailureCopy {
  readonly message: string;
  /** Retry (restart the host) can help; a policy block cannot be retried away. */
  readonly retry: boolean;
}

/** A Retry the desktop refused for a reason other than "no host here". */
export const RESTART_REFUSED = "restartRefused";

const LOG_HINT = "The chat host's log is in the chat-host folder of Ticketry's data directory.";

const FAILURES: Readonly<Record<string, ChatHostFailureCopy>> = {
  homeInUse: {
    message: "Chat host could not start: another T3 Code server is using this profile's chat home. Quit that server, then Retry.",
    retry: true,
  },
  managedPolicy: {
    message: "Chat host could not start: a managed policy on this Mac blocks T3 Code. Ask your administrator to allow it, then restart Ticketry.",
    retry: false,
  },
  signInRefused: {
    message: `Chat host stopped: it refused Ticketry's sign-in. Retry to start it again. ${LOG_HINT}`,
    retry: true,
  },
  spawnFailed: {
    message: "Chat host could not start: macOS would not run the T3 program. Reinstall it from Settings > Conversations, or see the log in the chat-host folder of Ticketry's data directory.",
    retry: true,
  },
  executableChanged: {
    message: "The installed chat host changed after it was checked, so Ticketry will not run it. Reinstall it from Settings > Conversations.",
    retry: false,
  },
  gaveUp: {
    message: `Chat host stopped: it failed to start five times in a row. Retry to try again. ${LOG_HINT}`,
    retry: true,
  },
  settingsRefused: {
    message: `Chat host stopped: it would not accept Ticketry's settings. Retry to try again. ${LOG_HINT}`,
    retry: true,
  },
  [RESTART_REFUSED]: {
    message: "Ticketry could not restart the chat host. Retry, or restart Ticketry if this keeps happening.",
    retry: true,
  },
};

/** Where a new pairing link is pasted. */
const PAIRING_PLACE = "Settings > Conversations";

/**
 * Only an attached launch sends these. Neither is retried: a check finds the
 * same sign-in and the same server until the person acts.
 */
const ATTACHED_FAILURES: Readonly<Record<string, ChatHostFailureCopy>> = {
  [CHAT_HOST_SIGN_IN_EXPIRED]: {
    message: `T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link in ${PAIRING_PLACE}.`,
    retry: false,
  },
  [CHAT_HOST_SERVER_CHANGED]: {
    message: `A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link in ${PAIRING_PLACE}.`,
    retry: false,
  },
};

/** An attached launch with no T3 Code server saved (the host reads Off). */
export const T3_CODE_NOT_CONNECTED =
  `Ticketry is not connected to T3 Code. Paste a pairing link in ${PAIRING_PLACE}.`;

/** T3 Code did not answer: the attached launch's "chat host is not running". */
export const T3_CODE_NOT_RUNNING = "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.";

/** The text for a T3 build Ticketry does not manage, which names the variable. */
const EXTERNAL_FAILURES: Readonly<Record<string, ChatHostFailureCopy>> = {
  spawnFailed: {
    message: "Chat host could not start: the T3 program would not run. Check that TICKETRY_T3_EXECUTABLE names the T3 build, then Retry.",
    retry: true,
  },
};

const owns = (table: object, code: string) => Object.prototype.hasOwnProperty.call(table, code);

export function chatHostFailureCopy(
  reason: string | null | undefined,
  { external = false, attached = false }: { external?: boolean; attached?: boolean } = {},
): ChatHostFailureCopy {
  const code = reason?.trim() || null;
  if (code && owns(ATTACHED_FAILURES, code)) return ATTACHED_FAILURES[code];
  if (attached) {
    // Any other failure there: Check again polls T3 Code once; nothing restarts.
    return {
      message: `Ticketry could not use T3 Code${code ? ` (${code})` : ""}. Open T3 Code, then Check again.`,
      retry: true,
    };
  }
  if (code && external && owns(EXTERNAL_FAILURES, code)) return EXTERNAL_FAILURES[code];
  if (code && owns(FAILURES, code)) return FAILURES[code];
  return {
    message: `Chat host stopped${code ? ` (${code})` : ""}. Retry to start it again. ${LOG_HINT}`,
    retry: true,
  };
}

/**
 * One sentence for an attached launch's host when it is not Ready, for the
 * surfaces that show a note rather than the tab body: the failure's own
 * sentence for a sign-in or server change, "not connected" when no server
 * is saved (Off), otherwise "T3 Code is not running".
 */
export function attachedHostSentence(host: Pick<ChatHostStatus, "state" | "reason">): string {
  if (host.state === "off") return T3_CODE_NOT_CONNECTED;
  const code = host.reason?.trim() || null;
  if (host.state === "failed" && code && owns(ATTACHED_FAILURES, code)) return ATTACHED_FAILURES[code].message;
  return T3_CODE_NOT_RUNNING;
}

/** Whether an attached host's sentence points at Settings (a new pairing link). */
export function attachedHostNeedsSettings(host: Pick<ChatHostStatus, "state" | "reason">): boolean {
  if (host.state === "off") return true;
  const code = host.reason?.trim() || null;
  return host.state === "failed" && code !== null && owns(ATTACHED_FAILURES, code);
}
