import type { GlobalMcpConnectionResult } from "../../runtime";

/** Only fixed guidance reaches the UI; provider output can contain secrets. */
export function globalMcpConnectionGuidance(result: GlobalMcpConnectionResult): string {
  if (result.outcome === "checking") return "Initializing the configured MCP connection and checking Ticketry's heartbeat.";
  if (result.outcome === "connected") return "Ticketry's heartbeat was verified. Reconnect existing CLI sessions through their MCP controls.";
  switch (result.reason) {
    case "timeout":
      return "The provider connection timed out. Keep Ticketry running, check the configured command, then check connections again.";
    case "spawn_failed":
      return "The configured MCP executable is unavailable. Reinstall or repair its path, then check connections again.";
    case "invalid_initialize_response":
    case "invalid_heartbeat_response":
    case "invalid_response":
    case "response_too_large":
      return "The configured server returned an invalid Ticketry heartbeat. Check the provider's ticketry entry, then check connections again.";
    case "configuration_missing":
      return "This provider has no configured ticketry server. Set up global MCP, then check connections again.";
    case "provider_not_installed":
      return "Install this provider, retry global MCP setup, then check connections again.";
    case "configuration_path_unavailable":
    case "configuration_read_failed":
      return "Check access to this provider's configuration, then check connections again.";
    case "invalid_configuration":
      return "Repair this provider's configuration syntax, then check connections again.";
    case "connection_disabled":
    case "heartbeat_disallowed":
      return "Enable the configured ticketry server and allow its mcp_ping tool in this provider, then check connections again.";
    case "unsupported_connection":
      return "This provider's configured connection settings are unsupported. Use the Ticketry stdio server, then check connections again.";
    case "environment_unavailable":
      return "A configured environment variable is unavailable. Restore the provider's required environment, then check connections again.";
    case "transport_failed":
    case "connection_closed":
    case "heartbeat_failed":
      return "The configured MCP connection could not reach Ticketry. Keep Ticketry running or restart it, verify the provider's command, then check connections again.";
    case "worker_unavailable":
      return "The connection check could not complete. Retry setup or check connections again. If the problem persists, restart Ticketry.";
    case "setup_not_accepted":
      return "Set up global MCP before checking provider connections.";
    case "registration_refused":
      return "Registration was refused, so this connection was not checked. Resolve the registration problem, retry setup, then check connections again.";
    case "development_instance":
    case "development_build":
      return "Live connection checks are unavailable in development. Use installed Ticketry to check this provider.";
    default:
      return "Check this provider's Ticketry configuration, keep Ticketry running, then check connections again.";
  }
}
