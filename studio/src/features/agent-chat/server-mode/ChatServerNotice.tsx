import type { Ref } from "react";
import { ChatStateIcon } from "../ChatStateIcon";
import { LiveStatusText } from "../LiveStatusText";
import type { ServerLineTone } from "./chatServerView";

const TONE_CLASS: Record<ServerLineTone, string> = {
  neutral: "text-text-secondary",
  success: "text-lifecycle-success",
  warning: "text-lifecycle-attention",
  error: "text-lifecycle-danger",
};

/**
 * One line of the Chat server block, always mounted so its live regions are
 * on the page before it speaks: an empty text keeps the regions, hidden.
 * Errors and warnings carry an icon as well as their colour; an error is
 * read from the alert region.
 */
export function ChatServerNotice({
  id,
  text,
  tone,
  focusRef,
  testId,
  className = "",
}: {
  id?: string;
  text: string;
  tone: ServerLineTone;
  focusRef?: Ref<HTMLDivElement>;
  testId?: string;
  className?: string;
}) {
  const icon = tone === "error" || tone === "warning" ? <ChatStateIcon kind={tone} /> : null;
  return (
    <div
      id={id}
      ref={focusRef}
      tabIndex={focusRef ? -1 : undefined}
      data-testid={testId}
      data-tone={text ? tone : undefined}
      className={`flex min-w-0 items-start gap-2 text-sm outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-focus-accent ${TONE_CLASS[tone]} ${text ? "" : "sr-only"} ${className}`}
    >
      {text ? icon : null}
      <p className="min-w-0">
        <LiveStatusText text={text} alert={tone === "error"} />
      </p>
    </div>
  );
}
