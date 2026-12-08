import type { ReactNode } from "react";
import { IconAlertTriangle, IconCheckCircle, IconInfo } from "../../shared/ui/icons";
import { useAfterDelay } from "./useAfterDelay";

export type PhoneTone = "success" | "attention" | "danger" | "neutral";

const TONE_CLASS: Record<PhoneTone, string> = {
  success: "text-lifecycle-success",
  attention: "text-lifecycle-attention",
  danger: "text-lifecycle-danger",
  neutral: "text-text-secondary",
};

/**
 * One line of state: an icon and text, never colour alone. Danger lines are
 * alerts; the rest are polite status lines unless `live` is off (a line that
 * is drawn on load, not announced).
 */
export function PhoneStatusText({
  tone,
  children,
  action,
  id,
  live = true,
}: {
  tone: PhoneTone;
  children: ReactNode;
  action?: ReactNode;
  id?: string;
  live?: boolean;
}) {
  const Icon = tone === "success" ? IconCheckCircle : tone === "neutral" ? IconInfo : IconAlertTriangle;
  const role = !live ? undefined : tone === "danger" ? "alert" : "status";
  return (
    <div id={id} role={role} className={`flex flex-wrap items-start gap-x-3 gap-y-1 text-sm ${TONE_CLASS[tone]}`}>
      <span className="flex min-w-0 flex-1 items-start gap-1.5">
        <Icon size={14} className="mt-0.5 shrink-0" />
        <span className="min-w-0">{children}</span>
      </span>
      {action}
    </div>
  );
}

/** A busy line whose spinner and text appear only after 300 ms. */
export function PhoneBusyText({ busy, children }: { busy: boolean; children: ReactNode }) {
  const shown = useAfterDelay(busy);
  if (!shown) return null;
  return (
    <span role="status" className="flex items-center gap-1.5 text-sm text-text-muted">
      <span
        aria-hidden="true"
        className="size-3 border-2 border-text-muted border-t-transparent motion-safe:animate-spin"
      />
      {children}
    </span>
  );
}
