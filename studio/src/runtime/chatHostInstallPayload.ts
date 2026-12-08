// The chat host install status (D-43) as the desktop sends it on
// `chat-host-install` and answers its install commands: camelCase, tagged by
// `state`, every value carrying the pin's `version` and `archiveBytes` (a
// build without chat carries no pin, so its `unsupported` has neither).
// `attached` is a launch that uses the person's own T3 Code server: nothing
// is installed there, and every install command is refused `attachedServer`.

export type ChatHostInstallReason =
  | "offline"
  | "network"
  | "releaseMissing"
  | "insecureRedirect"
  | "sizeMismatch"
  | "checksumMismatch"
  | "extractRefused"
  | "treeMismatch"
  | "diskFull"
  | "writeFailed"
  | "wrongFile";

/** Why an install command did not act. */
export type ChatHostInstallRefusal = "unsupported" | "external" | "attachedServer" | "notOwned" | "busy";

type Pinned = {
  /** The pinned T3 Code release, e.g. "0.1.14"; null only without chat. */
  readonly version: string | null;
  /** The release archive's size in bytes; null only without chat. */
  readonly archiveBytes: number | null;
};

export type ChatHostInstallStatus = Pinned & (
  | { readonly state: "unsupported" }
  | { readonly state: "external" }
  | { readonly state: "attached" }
  | { readonly state: "notOwned" }
  | { readonly state: "checking" }
  | { readonly state: "notInstalled"; readonly partialBytes: number; readonly complete: boolean }
  | { readonly state: "updateNeeded"; readonly installedVersion: string; readonly partialBytes: number }
  | { readonly state: "downloading"; readonly received: number; readonly total: number; readonly attempt: number }
  | {
    readonly state: "retrying";
    readonly inSeconds: number;
    readonly attempt: number;
    readonly reason: "connect" | "lost";
  }
  | { readonly state: "verifying" }
  | { readonly state: "unpacking"; readonly files: number; readonly totalFiles: number }
  | { readonly state: "installed" }
  | { readonly state: "damaged" }
  | {
    readonly state: "failed";
    readonly reason: ChatHostInstallReason;
    readonly partialBytes: number;
    readonly needed: number | null;
    readonly available: number | null;
  }
);

/** An install command's answer: the status after acting, or why it did not act. */
export type ChatHostInstallAnswer =
  | { readonly kind: "status"; readonly status: ChatHostInstallStatus }
  | { readonly kind: "refused"; readonly refusal: ChatHostInstallRefusal };

const REASONS: ReadonlySet<string> = new Set<ChatHostInstallReason>([
  "offline", "network", "releaseMissing", "insecureRedirect", "sizeMismatch", "checksumMismatch",
  "extractRefused", "treeMismatch", "diskFull", "writeFailed", "wrongFile",
]);
const REFUSALS: ReadonlySet<string> = new Set<ChatHostInstallRefusal>([
  "unsupported", "external", "attachedServer", "notOwned", "busy",
]);

const reported = new Set<string>();

/** Logs an unknown value once per page; the page reads it as `checking`. */
function unknown(what: string, value: unknown): null {
  const key = `${what}:${JSON.stringify(value)}`;
  if (!reported.has(key)) {
    reported.add(key);
    console.warn(`[chat-host-install] unknown ${what}; showing checking`, value);
  }
  return null;
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

function record(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

/** One status without the pin's envelope. */
type Variant = ChatHostInstallStatus extends infer S ? S extends Pinned ? Omit<S, keyof Pinned> : never : never;

/** The state-specific fields, or null when any is missing or malformed. */
function variant(payload: Record<string, unknown>): Variant | null {
  const state = payload.state;
  switch (state) {
    case "unsupported":
    case "external":
    case "attached":
    case "notOwned":
    case "checking":
    case "verifying":
    case "installed":
    case "damaged":
      return { state } as const;
    case "notInstalled": {
      const partialBytes = count(payload.partialBytes);
      if (partialBytes === null || typeof payload.complete !== "boolean") return null;
      return { state, partialBytes, complete: payload.complete } as const;
    }
    case "updateNeeded": {
      const installedVersion = text(payload.installedVersion);
      const partialBytes = count(payload.partialBytes);
      if (installedVersion === null || partialBytes === null) return null;
      return { state, installedVersion, partialBytes } as const;
    }
    case "downloading": {
      const [received, total, attempt] = [count(payload.received), count(payload.total), count(payload.attempt)];
      if (received === null || total === null || attempt === null) return null;
      return { state, received, total, attempt } as const;
    }
    case "retrying": {
      const [inSeconds, attempt] = [count(payload.inSeconds), count(payload.attempt)];
      const reason = payload.reason;
      if (inSeconds === null || attempt === null || (reason !== "connect" && reason !== "lost")) return null;
      return { state, inSeconds, attempt, reason } as const;
    }
    case "unpacking": {
      const [files, totalFiles] = [count(payload.files), count(payload.totalFiles)];
      if (files === null || totalFiles === null) return null;
      return { state, files, totalFiles } as const;
    }
    case "failed": {
      const partialBytes = count(payload.partialBytes);
      const reason = typeof payload.reason === "string" && REASONS.has(payload.reason)
        ? (payload.reason as ChatHostInstallReason)
        : null;
      if (partialBytes === null || reason === null) return null;
      return {
        state, reason, partialBytes,
        needed: count(payload.needed), available: count(payload.available),
      } as const;
    }
    default:
      return null;
  }
}

/** Narrows one install status payload; anything unknown reads as `checking`. */
export function parseChatHostInstallStatus(value: unknown): ChatHostInstallStatus {
  const payload = record(value);
  const parsed = payload ? variant(payload) : null;
  const pinned: Pinned = {
    version: text(payload?.version),
    archiveBytes: count(payload?.archiveBytes),
  };
  if (!parsed) unknown("install status", value);
  return Object.freeze({ ...pinned, ...(parsed ?? { state: "checking" }) });
}

/** Narrows an install command's answer: `{refused}` or a status. */
export function parseChatHostInstallAnswer(value: unknown): ChatHostInstallAnswer {
  const refused = record(value)?.refused;
  if (refused !== undefined) {
    if (typeof refused === "string" && REFUSALS.has(refused)) {
      return Object.freeze({ kind: "refused", refusal: refused as ChatHostInstallRefusal });
    }
    unknown("refusal", refused);
    return Object.freeze({ kind: "refused", refusal: "busy" });
  }
  return Object.freeze({ kind: "status", status: parseChatHostInstallStatus(value) });
}
