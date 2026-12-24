export const FOCUS_RING =
  "outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-accent";

/** A choice in the box: quiet until pointed at, so Run stays the one loud thing. */
export const CONTROL =
  `inline-flex h-7 min-w-0 items-center gap-1.5 px-2 text-sm hover:bg-pane-title active:bg-pane-border aria-expanded:bg-pane-title disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:bg-transparent ${FOCUS_RING}`;

export const OUTLINED =
  `inline-flex h-7 flex-none items-center gap-1.5 border border-pane-border px-2.5 text-sm text-text-primary hover:border-focus-accent hover:bg-pane-title active:bg-pane-border disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:border-pane-border disabled:hover:bg-transparent ${FOCUS_RING}`;
