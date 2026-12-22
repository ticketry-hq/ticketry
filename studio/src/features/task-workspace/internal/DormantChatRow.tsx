import { useId } from "react";
import type { DormantChatEntry } from "./dormantChatEntry";

export function DormantChatRow({
  chat,
  busy,
  error,
  onReopen,
  className,
}: {
  chat: DormantChatEntry;
  busy: boolean;
  error?: string;
  onReopen: () => void;
  className: string;
}) {
  const id = useId();
  const date = new Date(chat.closedAt);
  const dateLabel = Number.isNaN(date.getTime()) ? chat.closedAt : date.toLocaleString(
    undefined, { dateStyle: "medium", timeStyle: "short" },
  );

  return (
    <div role="none">
      <button
        type="button"
        role="menuitem"
        aria-label={`Reopen chat ${chat.title}`}
        aria-describedby={error ? `${id}-detail ${id}-error` : `${id}-detail`}
        aria-disabled={busy || undefined}
        aria-busy={busy || undefined}
        onClick={onReopen}
        className={`${className} items-start text-text-primary focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-focus-accent aria-disabled:cursor-wait`}
      >
        <span aria-hidden>↻</span>
        <span className="min-w-0">
          <span className="block truncate">{busy ? "Reopening…" : chat.title}</span>
          <span id={`${id}-detail`} className="block text-text-muted">
            <time dateTime={chat.closedAt}>{dateLabel}</time>
            {chat.closedBy === "t3" && " · Settled in T3"}
          </span>
        </span>
      </button>
      {busy && <span role="status" className="sr-only">Reopening {chat.title}</span>}
      {error && (
        <div id={`${id}-error`} role="alert" className="px-3 pb-1 text-xs text-lifecycle-danger">
          <span aria-hidden>! </span>{error}
        </div>
      )}
    </div>
  );
}
