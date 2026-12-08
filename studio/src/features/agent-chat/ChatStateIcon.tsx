const ICON_TONE = {
  error: "text-lifecycle-danger",
  ended: "text-text-muted",
  warning: "text-lifecycle-attention",
} as const;

/** Inline glyphs for the chat body's error, warning and ended states (no icon library). */
export function ChatStateIcon({ kind }: { kind: "error" | "ended" | "warning" }) {
  return (
    <svg
      aria-hidden="true"
      data-testid={`agent-chat-icon-${kind}`}
      viewBox="0 0 16 16"
      className={`h-5 w-5 shrink-0 ${ICON_TONE[kind]}`}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
    >
      {kind === "warning" ? (
        <>
          <path d="M8 2.25 14.25 13.25H1.75z" strokeLinejoin="round" />
          <path d="M8 6.5v3" />
          <path d="M8 11.5h.01" />
        </>
      ) : (
        <circle cx="8" cy="8" r="6.25" />
      )}
      {kind === "warning" ? null : kind === "error" ? (
        <>
          <path d="M8 4.75v3.75" />
          <path d="M8 11.25h.01" />
        </>
      ) : (
        <path d="M5.25 8h5.5" />
      )}
    </svg>
  );
}

/** The chat glyph shown on a chat tab beside its label. */
export function ChatTabGlyph() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className="h-3 w-3 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinejoin="round"
    >
      <path d="M2.75 3.25h10.5v7.5H7l-3 2.5v-2.5H2.75z" />
    </svg>
  );
}
