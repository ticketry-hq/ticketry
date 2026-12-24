/**
 * What the person typed and the Mac has not taken yet: replies being written,
 * replies on their way, and the new idea. Kept in this phone's storage, so a
 * reload or a closed app loses none of it.
 */
export interface IdeaDraft {
  readonly name: string;
  readonly description: string;
  readonly moduleId: string | null;
}

export interface OutgoingReply {
  /** Kept on Retry, so it cannot arrive twice. Only a reply the Mac turned down gets a new one. */
  readonly requestId: string;
  readonly runId: string;
  readonly text: string;
  readonly status: "sending" | "sent" | "failed";
  /** Why it failed. */
  readonly problem: string | null;
  /** The chat's last entry when it was sent; its own message comes after that. */
  readonly after: string | null;
}

export interface UnsentText {
  /** By ticket id. */
  readonly replies: Readonly<Record<string, string>>;
  readonly outgoing: readonly OutgoingReply[];
  readonly idea: IdeaDraft;
}

export interface UnsentTextStore {
  read(): UnsentText;
  update(change: (current: UnsentText) => Partial<UnsentText>): void;
  subscribe(listener: () => void): () => void;
}

const STORAGE_KEY = "ticketry-phone.unsent:v1";
export const EMPTY_IDEA: IdeaDraft = { name: "", description: "", moduleId: null };
const EMPTY: UnsentText = { replies: {}, outgoing: [], idea: EMPTY_IDEA };

const text = (value: unknown) => (typeof value === "string" ? value : "");

function load(): UnsentText {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null") as Partial<UnsentText> | null;
    if (!saved) return EMPTY;
    return {
      replies: Object.fromEntries(
        Object.entries(saved.replies ?? {}).filter(([, value]) => text(value)),
      ),
      outgoing: (Array.isArray(saved.outgoing) ? saved.outgoing : [])
        .filter((reply) => text(reply?.requestId) && text(reply.runId) && reply.status !== "sent")
        // The app closed before the Mac answered. Retry uses the same id, so it is safe.
        .map((reply) => ({
          ...reply,
          status: "failed" as const,
          problem: reply.problem ?? "Ticketry closed before your Mac answered. Retry cannot send it twice.",
        })),
      idea: {
        name: text(saved.idea?.name),
        description: text(saved.idea?.description),
        moduleId: text(saved.idea?.moduleId) || null,
      },
    };
  } catch {
    return EMPTY;
  }
}

/** For a phone leaving its Mac: none of that Mac's words stay behind. */
export function forgetUnsentText(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    /* Nothing was stored. */
  }
}

export function createUnsentText(): UnsentTextStore {
  let current = load();
  const listeners = new Set<() => void>();
  const save = (next: UnsentText) => {
    current = next;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {
      /* Without storage the text still lasts as long as the page. */
    }
    listeners.forEach((listener) => listener());
  };
  return {
    read: () => current,
    update: (change) => save({ ...current, ...change(current) }),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
