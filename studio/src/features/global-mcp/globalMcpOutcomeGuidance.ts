import type { GlobalMcpProviderResult } from "../../runtime";

/** Provider reason codes come from the shared desktop installation seam. */
export function globalMcpOutcomeGuidance(result: GlobalMcpProviderResult): string {
  switch (result.reason) {
    case "locked":
      return "Close the provider or other editor using its configuration, then retry setup.";
    case "foreign_entry":
      return "A user-authored ticketry entry was preserved. Rename or remove it in the provider configuration if you want Ticketry to manage this name, then retry setup.";
    case "provider_not_installed":
      return "Install this provider, then retry global MCP setup.";
    case "development_instance":
    case "development_build":
      return "Global registration is unavailable in development. Use installed Ticketry to register this provider.";
    case "setup_not_accepted":
      return "Setup acceptance was not available to the installer. Retry global MCP setup to save it again.";
    case "invalid_state":
      return "Repair the provider configuration syntax, then retry setup. The existing file was preserved.";
    case "state_changed":
      return "The provider configuration changed during setup. Wait for other edits to finish, then retry.";
    case "write_failed":
    case "state_read_failed":
    case "configuration_path_unavailable":
    case "registration_failed":
      return "Check access to the provider's user configuration and its directory, then retry setup.";
    case "worker_unavailable":
      return "Retry global MCP setup. If the installer is still unavailable, restart Ticketry and retry.";
    case "invalid_paths":
      return "Restart installed Ticketry so its packaged hook and data directory are available, then retry setup.";
    default:
      if (result.outcome === "failed" || result.outcome === "skipped") {
        return "Resolve the provider configuration problem, then retry global MCP setup.";
      }
      return "Registration is configured. Reconnect existing CLI sessions through their MCP controls.";
  }
}
