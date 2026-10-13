import type { GlobalMcpConnectionResult } from "../../runtime";
import { globalMcpConnectionGuidance } from "./globalMcpConnectionGuidance";

const labels: Record<GlobalMcpConnectionResult["outcome"], string> = {
  checking: "Checking connection…",
  connected: "Connected",
  failed: "Connection failed",
  skipped: "Connection check skipped",
};

export function GlobalMcpConnectionStatus({ provider, connection }: {
  provider: "claude" | "codex";
  connection: GlobalMcpConnectionResult;
}) {
  const name = provider === "claude" ? "Claude Code" : "Codex";
  return <section aria-label={`${name} connection`}
    className="border border-pane-border bg-pane-bg px-3 py-2 text-sm">
    <h3 className="font-semibold text-text-primary">{name} connection</h3>
    <p>{labels[connection.outcome]}</p>
    <p className="mt-1 text-xs text-text-muted">{globalMcpConnectionGuidance(connection)}</p>
  </section>;
}
