/**
 * What the person typed and the Mac has not taken yet: replies being written,
 * replies on their way, the new idea, the new conversation and texts being edited. Kept in this
 * device's storage, so a reload or a closed app loses none of it, and filed by Mac, because the
 * tickets, runs and requests in it mean nothing to another one.
 */
export interface IdeaDraft {
  readonly name: string;
  readonly description: string;
  readonly moduleId: string | null;
}

export interface ConversationDraft {
  readonly text: string;
  readonly moduleId: string | null;
  /** Null is the Mac's default. */
  readonly agent: "claude" | "codex" | null;
  /** The last try, whose answer may have been lost. */
  readonly request: ConversationRequest | null;
}

export interface ConversationRequest {
  readonly id: string;
  /** The module, agent and words it asked for. Asking for anything else is another request. */
  readonly asks: string;
}

/** A description or document being edited. */
export interface TextDraft {
  readonly text: string;
  /** What the Mac's text was when the edit began. */
  readonly startedFrom: string;
  /** The Mac's own mark of that text, where it keeps one. */
  readonly version: string | null;
}

export interface OutgoingReply {
  /** Kept on Retry, so it cannot arrive twice. Only a reply the Mac turned down gets a new one. */
  readonly requestId: string;
  readonly runId: string;
  /** The run's ticket: its words are found again there when the run itself is gone. */
  readonly ticketId: string | null;
  readonly text: string;
  /** Unconfirmed: the Mac has it, and cannot say yet whether the agent got it. */
  readonly status: "sending" | "unconfirmed" | "sent" | "failed";
  /** Why it failed. */
  readonly problem: string | null;
  /** The chat's last entry when it was sent; its own message comes after that. */
  readonly after: string | null;
  /** The chat's messages with these words when it was sent. Absent: the chat was not read yet. */
  readonly known?: readonly string[];
  /** Messages with these words that turned out to be another reply. */
  readonly taken?: readonly string[];
  /** By this device's clock. */
  readonly sentAt?: string;
  /** The Mac said that it did not arrive. */
  readonly turnedDown?: boolean;
}

export interface UnsentText {
  /** By the run they are for; see `replyKey`. */
  readonly replies: Readonly<Record<string, string>>;
  readonly outgoing: readonly OutgoingReply[];
  readonly idea: IdeaDraft;
  readonly conversation: ConversationDraft;
  /** By what they are of, such as `description:<ticket id>`. */
  readonly edits: Readonly<Record<string, TextDraft>>;
  /** Starts the Mac may not have answered, by what they are for, such as `conflict:<merge id>`. */
  readonly requests: Readonly<Record<string, ConversationRequest>>;
}

export interface UnsentTextStore {
  read(): UnsentText;
  update(change: (current: UnsentText) => Partial<UnsentText>): void;
  subscribe(listener: () => void): () => void;
}

/** By the Mac's own id, which stays when its address changes. */
const storageKey = (macId: string) => `ticketry-phone.unsent:v2:${macId}`;
/** Where the words of whichever Mac was paired used to be. */
const UNFILED_KEY = "ticketry-phone.unsent:v1";

/**
 * How often this phone left each Mac since the app opened. An answer can come
 * after that, and a store from before must not save it for the next pairing.
 */
const timesLeft = new Map<string, number>();
const leftSoFar = (macId: string) => timesLeft.get(macId) ?? 0;

export const EMPTY_IDEA: IdeaDraft = { name: "", description: "", moduleId: null };
export const EMPTY_CONVERSATION: ConversationDraft = {
  text: "", moduleId: null, agent: null, request: null,
};
const EMPTY: UnsentText = {
  replies: {}, outgoing: [], idea: EMPTY_IDEA, conversation: EMPTY_CONVERSATION, edits: {},
  requests: {},
};

/** Said of a reply whose answer never came because the app closed. */
export const CLOSED_BEFORE_ANSWER =
  "Ticketry closed before your Mac answered. Retry cannot send it twice.";

const text = (value: unknown) => (typeof value === "string" ? value : "");

const isRequest = (saved: ConversationRequest | null | undefined): saved is ConversationRequest =>
  !!text(saved?.id) && !!text(saved?.asks);

function savedConversation(saved: Partial<ConversationDraft> | undefined): ConversationDraft {
  const { agent, request } = saved ?? {};
  return {
    text: text(saved?.text),
    moduleId: text(saved?.moduleId) || null,
    agent: agent === "claude" || agent === "codex" ? agent : null,
    request: isRequest(request) ? request : null,
  };
}

function savedEdits(saved: Partial<Record<string, TextDraft>> | undefined): Record<string, TextDraft> {
  return Object.fromEntries(Object.entries(saved ?? {}).flatMap(([key, draft]) =>
    typeof draft?.text === "string" && typeof draft.startedFrom === "string"
      ? [[key, { text: draft.text, startedFrom: draft.startedFrom, version: text(draft.version) || null }]]
      : []));
}

function load(macId: string): UnsentText {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey(macId)) ?? "null") as Partial<UnsentText> | null;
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
          ticketId: text(reply.ticketId) || null,
          known: Array.isArray(reply.known) ? reply.known : undefined,
          taken: Array.isArray(reply.taken) ? reply.taken : undefined,
          ...(reply.status !== "unconfirmed" && {
            status: "failed" as const,
            problem: reply.problem ?? CLOSED_BEFORE_ANSWER,
          }),
        })),
      idea: {
        name: text(saved.idea?.name),
        description: text(saved.idea?.description),
        moduleId: text(saved.idea?.moduleId) || null,
      },
      conversation: savedConversation(saved.conversation),
      edits: savedEdits(saved.edits),
      requests: Object.fromEntries(Object.entries(saved.requests ?? {}).filter(([, one]) => isRequest(one))),
    };
  } catch {
    return EMPTY;
  }
}

/**
 * Files words kept before they were filed by Mac, once, when the app opens:
 * with the Mac it is paired with. Without one nobody knows whose they were.
 */
export function fileOldUnsentText(macId: string | null): void {
  try {
    const old = localStorage.getItem(UNFILED_KEY);
    if (old === null) return;
    // First, so a nearly full storage has room for them again.
    localStorage.removeItem(UNFILED_KEY);
    if (macId && localStorage.getItem(storageKey(macId)) === null) {
      localStorage.setItem(storageKey(macId), old);
    }
  } catch {
    /* Nothing was stored. */
  }
}

/** For a phone leaving its Mac: none of that Mac's words stay behind, or come back later. */
export function forgetUnsentText(macId: string): void {
  timesLeft.set(macId, leftSoFar(macId) + 1);
  try {
    localStorage.removeItem(storageKey(macId));
  } catch {
    /* Nothing was stored. */
  }
}

export function createUnsentText(macId: string): UnsentTextStore {
  let current = load(macId);
  const pairing = leftSoFar(macId);
  const listeners = new Set<() => void>();
  const save = (next: UnsentText) => {
    current = next;
    try {
      if (leftSoFar(macId) === pairing) localStorage.setItem(storageKey(macId), JSON.stringify(next));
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
