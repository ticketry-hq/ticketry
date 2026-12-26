/** One run's chat, exactly as the phone link serves it (Rust `RunConversation`). */

export type ConversationEntryKind = "person" | "agent" | "activity" | "error" | "notice";

export interface ConversationEntry {
  readonly id: string;
  readonly kind: ConversationEntryKind;
  readonly status: "running" | "done" | "failed";
  readonly text: string;
  readonly detail: string | null;
  readonly at: string | null;
}

export interface QuestionOption {
  readonly label: string;
  readonly description: string | null;
}

export interface PersonQuestion {
  readonly id: string;
  readonly header: string | null;
  readonly question: string;
  readonly multiSelect: boolean;
  readonly options: readonly QuestionOption[];
}

export type PermissionDecision = "accept" | "acceptForSession" | "decline";

export interface PersonRequest {
  readonly id: string;
  readonly kind: "question" | "permission";
  /** False once the agent stopped listening: readable, not answerable. */
  readonly answerable: boolean;
  readonly prompt: string;
  readonly questions: readonly PersonQuestion[];
  readonly decisions: readonly PermissionDecision[];
  readonly createdAt: string | null;
}

export interface RunConversation {
  readonly sequence: number;
  readonly working: boolean;
  readonly entries: readonly ConversationEntry[];
  readonly truncated: boolean;
  readonly request: PersonRequest | null;
}

/** `GET /runs/{id}/conversation?after=n` when nothing is newer than `n`. */
export interface UnchangedConversation {
  readonly unchanged: true;
}

export type PersonAnswer =
  /** Keyed by question id. */
  | { readonly answers: Readonly<Record<string, string>> }
  | { readonly decision: PermissionDecision };
