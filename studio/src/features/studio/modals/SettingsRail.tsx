import { useId, type ReactNode } from "react";
import { AppUpdateAvailabilityIndicator } from "../../app-updates";

/** The Settings section rail: titled groups of tab buttons. */
export function RailGroup({
  children,
  first = false,
  label,
}: {
  children: ReactNode;
  first?: boolean;
  label: string;
}) {
  const headingId = useId();

  return (
    <div
      role="group"
      aria-labelledby={headingId}
      className="contents max-md:flex max-md:gap-0.5"
    >
      <h2
        id={headingId}
        className={`mx-2 mb-1 border-b border-pane-border pb-1.5 text-sm font-semibold tracking-wide text-text-primary max-md:hidden ${
          first ? "pt-1" : "pt-3"
        }`}
      >
        {label}
      </h2>
      {children}
    </div>
  );
}

export function RailItem({
  active,
  label,
  onClick,
  updateAvailable = false,
}: {
  active: boolean;
  label: string;
  onClick: () => void;
  updateAvailable?: boolean;
}) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={active}
      aria-label={label}
      aria-describedby={
        updateAvailable ? "app-updates-tab-update-available" : undefined
      }
      onClick={onClick}
      className={
        active
          ? "border-l-2 border-focus-accent bg-pane-title px-2 py-1.5 text-left text-sm font-medium text-text-primary"
          : "border-l-2 border-transparent px-2 py-1.5 text-left text-sm text-text-secondary hover:text-text-primary"
      }
    >
      <span className="flex items-center gap-2">
        {label}
        {updateAvailable ? (
          <AppUpdateAvailabilityIndicator descriptionId="app-updates-tab-update-available" />
        ) : null}
      </span>
    </button>
  );
}
