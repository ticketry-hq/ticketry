import type { CSSProperties } from "react";

/**
 * Someone else's page inside the app, as on the Mac: its scripts run, but it
 * has no origin, so it reaches neither the app nor anything stored here.
 */
export function DesignFrame({ address, label, className, style }: {
  address: string;
  label: string;
  className?: string;
  style?: CSSProperties;
}) {
  return (
    <iframe
      title={label}
      src={address}
      sandbox="allow-scripts"
      className={className ? `design ${className}` : "design"}
      style={style}
    />
  );
}
