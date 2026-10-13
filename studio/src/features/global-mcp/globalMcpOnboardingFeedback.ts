import type { GlobalMcpSetupResult } from "../../runtime";
import { toast } from "../../state/clientStore";
import { globalMcpConnectionGuidance } from "./globalMcpConnectionGuidance";
import { globalMcpOutcomeGuidance } from "./globalMcpOutcomeGuidance";

/** A late setup failure remains visible after Welcome has given way to the tour. */
export function reportGlobalMcpOnboardingResult(result: GlobalMcpSetupResult): void {
  const problems = result.providers.filter((provider) =>
    provider.outcome === "failed" || provider.reason === "foreign_entry"
    || provider.connection?.outcome === "failed",
  );
  if (!problems.length) return;
  const statuses = result.providers.map((provider) => {
    const name = provider.provider === "claude" ? "Claude Code" : "Codex";
    const outcome = provider.outcome === "failed" ? "failed"
      : provider.connection?.outcome ?? provider.outcome;
    return `${name}: ${outcome.charAt(0).toUpperCase() + outcome.slice(1)}`;
  }).join(". ");
  const guidance = problems.map((provider) => {
    const name = provider.provider === "claude" ? "Claude Code" : "Codex";
    return `${name}: ${provider.outcome === "failed" || provider.reason === "foreign_entry"
      ? globalMcpOutcomeGuidance(provider)
      : globalMcpConnectionGuidance(provider.connection!)}`;
  }).join(" ");
  toast.error(`${statuses}. ${guidance} Open Settings → Global MCP to retry setup or check connections.`);
}

export function reportGlobalMcpOnboardingFailure(): void {
  toast.error("Global MCP setup could not be checked. Open Settings → Global MCP to retry setup or check connections. Your setup choice is saved.");
}
