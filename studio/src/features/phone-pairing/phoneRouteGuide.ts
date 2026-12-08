import type { ConnectGuide, TailscaleGuide } from "../../runtime";

/**
 * Setup commands built from the overview. Tailscale commands carry the
 * running sidecar's own port (the desktop formats them); T3 Connect commands
 * name the pinned executable and the sidecar's T3 home, never a bare `t3`
 * from PATH (D-65). Ticketry shows these and runs none of them.
 */

/** A path in single quotes, so 'Application Support' survives the shell. */
export function shellQuote(path: string): string {
  return `'${path.split("'").join("'\\''")}'`;
}

/** `T3CODE_HOME='<home>' '<pinned t3>' <subcommand> --base-dir '<home>'`. */
export function pinnedT3Command(guide: ConnectGuide, subcommand: string): string {
  const home = shellQuote(guide.t3Home);
  return `T3CODE_HOME=${home} ${shellQuote(guide.executable)} ${subcommand} --base-dir ${home}`;
}

/** The port an origin names, or the scheme's default. */
function originPort(origin: string): number | null {
  try {
    const url = new URL(origin);
    if (url.port) return Number(url.port);
    return url.protocol === "http:" ? 80 : 443;
  } catch {
    return null;
  }
}

/** The removal command for the port the saved address uses: 8443 or 443. */
export function tailscaleRemoveCommand(guide: TailscaleGuide, savedOrigin: string | null): string {
  return savedOrigin && originPort(savedOrigin) === 8443
    ? guide.alternateRemoveCommand
    : guide.removeCommand;
}

export interface GuideStep {
  readonly text: string;
  /** A command to show with Copy; absent for a step that is a button or prose. */
  readonly command?: string;
  /** The T3 Connect restart step is the Restart chat host button. */
  readonly restartButton?: boolean;
}

/**
 * Tailscale Serve steps. When the address reached a different T3 server, the
 * 8443 alternative comes first: this Mac's 443 already fronts another one.
 */
export function tailscaleSteps(
  guide: TailscaleGuide,
  savedOrigin: string | null,
  copy: { install: string; serve: string; paste: string; alternate: string; remove: string },
  { alternateFirst = false }: { alternateFirst?: boolean } = {},
): GuideStep[] {
  const serve = { text: copy.serve, command: guide.command };
  const alternate = { text: copy.alternate, command: guide.alternateCommand };
  return [
    { text: copy.install },
    ...(alternateFirst ? [alternate, serve] : [serve, alternate]),
    { text: copy.paste },
    { text: copy.remove, command: tailscaleRemoveCommand(guide, savedOrigin) },
  ];
}

export function t3ConnectSteps(
  guide: ConnectGuide,
  copy: { login: string; link: string; restartStep: string; approve: string },
): GuideStep[] {
  return [
    { text: copy.login, command: pinnedT3Command(guide, "connect login") },
    { text: copy.link, command: pinnedT3Command(guide, "connect link") },
    { text: copy.restartStep, restartButton: true },
    { text: copy.approve, command: pinnedT3Command(guide, "auth connect-device approve <code>") },
  ];
}

/** The Paired phones footnote's command for T3 Connect phones. */
export function connectDeviceCommand(guide: ConnectGuide): string {
  return pinnedT3Command(guide, "auth connect-device");
}
