import type { InstallProgressView } from "./chatHostInstallCopy";

const INDETERMINATE_FILL =
  "w-full opacity-60 bg-[repeating-linear-gradient(135deg,theme(colors.lifecycle.attention)_0_4px,transparent_4px_8px)] motion-safe:animate-pulse";

/**
 * The chat host install's progress bar: bytes while downloading, files while
 * unpacking, indeterminate while checking the download or waiting to retry.
 * Markup follows UpdateDownloadProgress.tsx; the words come from
 * chatHostInstallCopy. An indeterminate bar has no aria-valuenow and fills
 * the whole track with stripes, so no length can be read as a value (a
 * third-full bar after a full one read as progress going backwards); it
 * pulses only when the person allows motion.
 */
export function ChatHostDownloadProgress({
  progress,
  label,
  className = "",
}: {
  progress: InstallProgressView;
  /** The bar's accessible name. */
  label: string;
  className?: string;
}) {
  const percent = progress.percent;
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      {...(percent === null ? {} : { "aria-valuenow": percent })}
      aria-valuetext={progress.valueText}
      data-testid="chat-host-install-progress"
      className={`h-1 w-full max-w-xs bg-pane-border ${className}`}
    >
      <div
        data-testid="chat-host-install-progress-fill"
        className={`h-full ${percent === null ? INDETERMINATE_FILL : "bg-lifecycle-attention"}`}
        style={percent === null ? undefined : { width: `${percent}%` }}
      />
    </div>
  );
}
