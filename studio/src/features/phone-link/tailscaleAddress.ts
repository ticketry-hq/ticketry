/**
 * How a phone reaches the phone link from outside this Mac: Tailscale Serve
 * publishes the loopback port over HTTPS on the person's own tailnet. Ticketry
 * shows these commands and runs none of them.
 */

/**
 * Not 443 or 8443: the T3 Code section below offers those two for T3's own
 * server, and serving a second thing on a port replaces the first.
 */
export const TAILSCALE_HTTPS_PORT = 8444;

export const TAILSCALE_EXAMPLE_ADDRESS = `https://your-mac.your-tailnet.ts.net:${TAILSCALE_HTTPS_PORT}`;

/** The Mac app's own copy of the CLI, for a Mac where `tailscale` is not on PATH. */
export const TAILSCALE_APP_CLI = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";

export function tailscaleServeCommand(address: string): string {
  return `tailscale serve --bg --https=${TAILSCALE_HTTPS_PORT} ${new URL(address).origin}`;
}

export const TAILSCALE_STOP_COMMAND = `tailscale serve --https=${TAILSCALE_HTTPS_PORT} off`;
