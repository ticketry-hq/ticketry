import type { InstallProgressView } from "./chatHostInstallCopy";

/**
 * The chat host install's progress bar: bytes while downloading, files while
 * unpacking, indeterminate while checking the download or waiting to retry.
 * Markup follows UpdateDownloadProgress.tsx; the words come from
 * chatHostInstallCopy. An indeterminate bar has no aria-valuenow and pulses
 * only when the person allows motion.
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
        className={`h-full ${
          percent === null
            ? "w-1/3 bg-lifecycle-attention/60 motion-safe:animate-pulse"
            : "bg-lifecycle-attention"
        }`}
        style={percent === null ? undefined : { width: `${percent}%` }}
      />
    </div>
  );
}
