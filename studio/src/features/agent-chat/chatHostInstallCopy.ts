import type {
  ChatHostInstallReason,
  ChatHostInstallStatus,
} from "../../runtime/chatHostInstallPayload";
import type { ChatHostInstallCommand, ChatHostInstallCommandRefusal } from "./chatHostInstall";

/**
 * Every sentence and button label of the chat host install states, as the
 * Phase 5 UI state table writes them (D-43, D-44, D-51). Version and sizes
 * come from the status payload, so the page holds no copy of the pin. No
 * reason code is ever shown, and no sentence names an environment variable
 * except the external one.
 */

export interface InstallAction {
  readonly command: ChatHostInstallCommand;
  readonly label: string;
}

export interface InstallProgressView {
  /** 0 to 100, or null for an indeterminate bar. */
  readonly percent: number | null;
  readonly valueText: string;
}

export interface InstallCopy {
  /** The panel's sentence for the state. */
  readonly sentence: string;
  /** Error states carry an icon as well as text and colour; warning too. */
  readonly tone: "neutral" | "error" | "warning";
  /** Work in progress: the text is a status, not a decision. */
  readonly working: boolean;
  readonly progress: InstallProgressView | null;
  /** The buttons, main action first. */
  readonly actions: readonly InstallAction[];
  /** The composer's short note. */
  readonly note: string;
  /**
   * What a live region reads while the numbers after it tick: a prefix of
   * both `sentence` and `note` that changes only with the state, so a
   * screen reader hears "Downloading chat host" once, not each percent.
   * Null when the whole text is stable.
   */
  readonly live: string | null;
  /** Show the text only after this long (Checking). */
  readonly delayMs: number | null;
}

/** The release archive's asset name; `config/t3-pin.json` holds the same (parity test). */
export function chatHostAssetName(version: string): string {
  return `t3-${version}-darwin-arm64.tar.gz`;
}

/** The release page a person can download the asset from in a browser. */
export function chatHostReleasePage(version: string): string {
  return `github.com/pingdotgg/t3code/releases/tag/v${version}`;
}

/** Whole megabytes (10^6), for sizes on buttons and in space checks. */
function wholeMb(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

/** Megabytes with one decimal, for progress. */
function mb(bytes: number): string {
  return (bytes / 1_000_000).toFixed(1);
}

function percentOf(part: number, whole: number): number {
  return whole > 0 ? Math.min(100, Math.max(0, Math.round((part / whole) * 100))) : 0;
}

/** Download chat host (150 MB): every Download button states the size (D-44). */
export function chatHostDownloadLabel(archiveBytes: number | null): string {
  return archiveBytes ? `Download chat host (${wholeMb(archiveBytes)})` : "Download chat host";
}

function sized(label: string, archiveBytes: number | null): string {
  return archiveBytes ? `${label} (${wholeMb(archiveBytes)})` : label;
}

/**
 * The host line's Reinstall, offered when macOS would not run the managed T3
 * (spawnFailed): a confirmed step, since it deletes the installed copy.
 */
export function chatHostReinstallCopy(status: ChatHostInstallStatus): { confirm: string; label: string } {
  const product = status.version ? `T3 Code ${status.version}` : "T3 Code";
  const size = status.archiveBytes ? ` (${wholeMb(status.archiveBytes)})` : "";
  return {
    confirm: `Reinstalling deletes the installed ${product} and downloads it again${size}.`,
    label: sized("Reinstall", status.archiveBytes),
  };
}

export const NOT_OWNED_SENTENCE =
  "Another Ticketry window owns this data folder, so this one cannot install the chat host. Use that window, or quit it and reopen Ticketry.";

export const EXTERNAL_SENTENCE =
  "Chat host: a T3 build that Ticketry does not manage, named by TICKETRY_T3_EXECUTABLE or the development endpoint file (TICKETRY_AGENT_CHAT_DEV).";

/** An attached launch installs nothing; no surface draws an install state for it. */
export const ATTACHED_SENTENCE = "Chat runs in your own T3 Code, so Ticketry installs no chat host.";

export const CHECKING_SENTENCE = "Checking the chat host…";
export const CHECKING_DELAY_MS = 1000;

const REFUSALS: Readonly<Record<ChatHostInstallCommandRefusal, string>> = {
  unsupported: "Chat needs macOS 14 or later.",
  external: "This build uses a chat host Ticketry does not manage.",
  attachedServer: ATTACHED_SENTENCE,
  notOwned: NOT_OWNED_SENTENCE,
  busy: "An install is already running.",
  commandFailed: "Ticketry could not reach its chat host installer. Try again, or restart Ticketry.",
};

/** The inline line shown under the button whose command was refused. */
export function installRefusalCopy(refusal: ChatHostInstallCommandRefusal): string {
  return REFUSALS[refusal];
}

const FROM_FILE: InstallAction = { command: "installFromFile", label: "Install from a file…" };
const RETRY: InstallAction = { command: "install", label: "Retry" };
const CANCEL: InstallAction = { command: "cancel", label: "Cancel" };

function base(sentence: string, overrides: Partial<InstallCopy> = {}): InstallCopy {
  return {
    sentence, tone: "neutral", working: false, progress: null,
    actions: [], note: sentence, delayMs: null, live: null, ...overrides,
  };
}

/** The download button for a state that may hold a paused partial. */
function resumeOr(download: string, partialBytes: number): InstallAction {
  return { command: "install", label: partialBytes > 0 ? "Resume download" : download };
}

function failedCopy(
  reason: ChatHostInstallReason,
  status: Extract<ChatHostInstallStatus, { state: "failed" }>,
  product: string,
  version: string | null,
): InstallCopy {
  const error = (sentence: string, actions: readonly InstallAction[]) =>
    base(sentence, { tone: "error", actions, note: "Chat host download failed." });
  switch (reason) {
    case "offline":
    case "network":
    case "insecureRedirect": {
      const where = version
        ? ` Behind a proxy or firewall? Download ${chatHostAssetName(version)} from ${chatHostReleasePage(version)} in a browser, then install it from the file.`
        : "";
      return error(
        `Could not reach GitHub to download the chat host. Check the connection, then Retry.${where}`,
        [RETRY, FROM_FILE],
      );
    }
    case "checksumMismatch":
    case "sizeMismatch":
      return error(`The download was not the expected ${product}, so Ticketry deleted it. Nothing from it was run.`, [RETRY]);
    case "extractRefused":
    case "treeMismatch":
      return error(
        "The download held files Ticketry does not install, so it was deleted. Nothing from it was run. Retry; if this happens again, the release has changed.",
        [RETRY],
      );
    case "releaseMissing":
      return error(
        `GitHub no longer offers ${product}. Update Ticketry, or install it from a file you already have.`,
        [FROM_FILE, RETRY],
      );
    case "diskFull": {
      const sizes = status.needed !== null && status.available !== null
        ? `the chat host needs ${wholeMb(status.needed)} free and this disk has ${wholeMb(status.available)}`
        : "the chat host does not fit on this disk";
      return error(`Not enough space: ${sizes}. Free some space, then Retry.`, [RETRY]);
    }
    case "writeFailed":
      return error(
        "Could not write the chat host into the chat-host/runtime folder of Ticketry's data directory. Check that the disk is writable, then Retry.",
        [RETRY],
      );
    case "wrongFile":
      return error(
        `That file is not ${product} for this Mac.${version ? ` Choose ${chatHostAssetName(version)}.` : ""}`,
        [FROM_FILE, resumeOr(chatHostDownloadLabel(status.archiveBytes), status.partialBytes)],
      );
  }
}

const DOWNLOADING = "Downloading chat host";
const INSTALLING = "Installing";

/** The copy, progress and actions for one install status. */
export function installCopyFor(status: ChatHostInstallStatus): InstallCopy {
  const version = status.version;
  const product = version ? `T3 Code ${version}` : "T3 Code";
  const archive = status.archiveBytes;
  const download = chatHostDownloadLabel(archive);
  switch (status.state) {
    case "unsupported":
      return base(REFUSALS.unsupported);
    case "external":
      return base(EXTERNAL_SENTENCE);
    case "attached":
      return base(ATTACHED_SENTENCE);
    case "notOwned":
      return base(NOT_OWNED_SENTENCE, { tone: "warning" });
    case "checking":
      return base(CHECKING_SENTENCE, { working: true, delayMs: CHECKING_DELAY_MS });
    case "notInstalled": {
      if (status.complete) {
        return base(`${product} is downloaded but not installed yet.`, {
          actions: [{ command: "install", label: "Finish installing" }],
        });
      }
      if (status.partialBytes > 0) {
        const of = archive ? ` of ${mb(archive)}` : "";
        return base(`Download paused: ${mb(status.partialBytes)}${of} MB.`, {
          actions: [{ command: "install", label: "Resume download" }, FROM_FILE],
        });
      }
      const size = archive ? `a one-time ${wholeMb(archive)} download` : "a one-time download";
      return base(`Chat runs in ${product}, ${size} from GitHub.`, { actions: [{ command: "install", label: download }, FROM_FILE] });
    }
    case "updateNeeded":
      return base(
        `This version of Ticketry needs ${product}. You have ${status.installedVersion}. Chats started in ${status.installedVersion} stay; new chats wait for the update.`,
        { actions: [resumeOr(sized("Download update", archive), status.partialBytes), FROM_FILE] },
      );
    case "downloading": {
      const total = status.total || archive || 0;
      const sentence = `${DOWNLOADING} — ${mb(status.received)} of ${mb(total)} MB`;
      const percent = percentOf(status.received, total);
      return base(sentence, {
        working: true, actions: [CANCEL], live: DOWNLOADING,
        progress: { percent, valueText: `${mb(status.received)} of ${mb(total)} MB` },
        note: `${DOWNLOADING} — ${percent}%`,
      });
    }
    case "retrying": {
      const why = status.reason === "connect" ? "Could not connect." : "Connection lost.";
      // The desktop sends Retrying once per wait, so a count of seconds would
      // never count down: say "shortly" and count the retries instead.
      const wait = "Trying again shortly";
      return base(`${why} ${wait} (retry ${Math.max(1, status.attempt - 1)} of 3).`, {
        working: true, actions: [CANCEL], note: wait,
        progress: { percent: null, valueText: wait },
      });
    }
    case "verifying":
      return base("Checking the download…", {
        working: true, progress: { percent: null, valueText: "Checking the download" },
      });
    case "unpacking": {
      const percent = percentOf(status.files, status.totalFiles);
      const files = `${status.files.toLocaleString("en-US")} of ${status.totalFiles.toLocaleString("en-US")} files`;
      return base(`${INSTALLING} — ${files}`, {
        working: true, progress: { percent, valueText: files }, note: `${INSTALLING} — ${percent}%`, live: INSTALLING,
      });
    }
    case "installed":
      return base(`Chat host installed (${product}).`);
    case "damaged":
      return base("The installed chat host changed after it was checked, so Ticketry will not run it.", {
        tone: "error", actions: [{ command: "reinstall", label: sized("Reinstall", archive) }],
      });
    case "failed":
      return failedCopy(status.reason, status, product, version);
  }
}
