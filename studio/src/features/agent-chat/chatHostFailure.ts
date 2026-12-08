/**
 * What a failed chat host tells the person: what failed and why in plain
 * words, the next step, and whether Retry can help. The reasons are the
 * supervisor's wire codes (`host_status.rs`); `restartRefused` is this page's
 * own, for a Retry the desktop refused. Copy for the chat host Ticketry
 * installs never names an environment variable (D-51); only a T3 build from
 * an external source (TICKETRY_T3_EXECUTABLE or the development endpoint
 * file) keeps the text that names it.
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
  { external = false }: { external?: boolean } = {},
): ChatHostFailureCopy {
  const code = reason?.trim() || null;
  if (code && external && owns(EXTERNAL_FAILURES, code)) return EXTERNAL_FAILURES[code];
  if (code && owns(FAILURES, code)) return FAILURES[code];
  return {
    message: `Chat host stopped${code ? ` (${code})` : ""}. Retry to start it again. ${LOG_HINT}`,
    retry: true,
  };
}
