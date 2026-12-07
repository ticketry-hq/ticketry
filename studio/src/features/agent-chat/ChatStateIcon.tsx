/** Inline glyphs for the chat body's error and ended states (no icon library). */
export function ChatStateIcon({ kind }: { kind: "error" | "ended" }) {
  return (
    <svg
      aria-hidden="true"
      data-testid={`agent-chat-icon-${kind}`}
      viewBox="0 0 16 16"
      className={`h-5 w-5 ${kind === "error" ? "text-lifecycle-danger" : "text-text-muted"}`}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
    >
      <circle cx="8" cy="8" r="6.25" />
      {kind === "error" ? (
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
