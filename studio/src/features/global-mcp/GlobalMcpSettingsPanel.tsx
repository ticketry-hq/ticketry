import { useState } from "react";
import type { GlobalMcpSetupResult } from "../../runtime";
import {
  SETTINGS_SECTION_HEADING_CLASS,
  settingsButtonClass,
} from "../../shared/ui/SettingsPrimitives";
import { checkGlobalMcpConnections, installGlobalMcpSetup, useGlobalMcpSetupDecisionQuery } from "./globalMcpSetup";
import { globalMcpOutcomeGuidance } from "./globalMcpOutcomeGuidance";
import { GlobalMcpConnectionStatus } from "./GlobalMcpConnectionStatus";

export function GlobalMcpSettingsPanel() {
  const decision = useGlobalMcpSetupDecisionQuery();
  const [activity, setActivity] = useState<"install" | "check" | null>(null);
  const installing = activity === "install";
  const busy = activity !== null;
  const [result, setResult] = useState<{ action: "install" | "check"; value: GlobalMcpSetupResult } | null>(null);
  const [error, setError] = useState<"install" | "check" | null>(null);

  async function attempt(action: "install" | "check") {
    setActivity(action);
    setError(null);
    setResult(null);
    try {
      setResult({ action, value: await (action === "install" ? installGlobalMcpSetup() : checkGlobalMcpConnections()) });
    } catch {
      setError(action);
    } finally {
      setActivity(null);
    }
  }

  return (
    <section aria-label="Global MCP setup" className="space-y-4">
      <h2 className={SETTINGS_SECTION_HEADING_CLASS}>Global MCP</h2>
      <p className="text-sm text-text-muted">
        Connect Claude Code and Codex sessions started anywhere on this computer
        to Ticketry while it is running. Setting up enables global MCP and adds a
        <code> ticketry </code>server to your user-level provider configuration.
        User-authored entries and unrelated settings are preserved.
      </p>
      {decision.isPending ? <p className="text-sm text-text-muted">Loading global MCP setup…</p> : null}
      {decision.error ? (
        <div className="space-y-2">
          <p role="alert" className="text-sm text-lifecycle-danger">Global MCP setup could not be loaded.</p>
          <button type="button" disabled={decision.isPending}
            className={settingsButtonClass("secondary")}
            onClick={() => { void decision.refetch().catch(() => {}); }}>
            Retry loading global MCP setup
          </button>
        </div>
      ) : null}
      {decision.data === "accepted" ? (
        <p className="text-sm text-text-secondary">
          Global MCP setup is enabled. Ticketry will retry registration when it starts.
        </p>
      ) : null}
      <button type="button" className={settingsButtonClass("primary")}
        disabled={busy || decision.isPending || !!decision.error}
        onClick={() => { void attempt("install"); }}>
        {installing ? "Setting up global MCP…" : decision.data === "accepted"
          ? "Retry global MCP setup" : "Set up global MCP"}
      </button>
      {decision.data === "accepted" ? <button type="button"
        className={settingsButtonClass("secondary")}
        disabled={busy || decision.isPending || !!decision.error}
        onClick={() => { void attempt("check"); }}>
        {activity === "check" ? "Checking global MCP connections…" : "Check global MCP connections"}
      </button> : null}
      {installing ? <p role="status" className="text-sm text-text-muted">Setting up global MCP…</p> : null}
      {error ? <div role="alert" className="text-sm text-lifecycle-danger">
        <p>{error === "check" ? "Global MCP connections could not be checked." : "Global MCP setup could not be completed."}</p>
        <p>{error === "check"
          ? "Keep Ticketry running, check the provider configuration, then check connections again."
          : "Check access to the provider configuration, then retry global MCP setup."}</p>
      </div> : null}
      {result?.action === "install" ? <div aria-live="polite" className="space-y-3">
        {result.value.providers.map((provider) => (
          <section key={provider.provider}
            aria-label={`${provider.provider === "claude" ? "Claude Code" : "Codex"} registration`}
            className="border border-pane-border bg-pane-bg px-3 py-2 text-sm">
            <h3 className="font-semibold text-text-primary">{provider.provider === "claude" ? "Claude Code" : "Codex"}</h3>
            <p>{provider.outcome.charAt(0).toUpperCase() + provider.outcome.slice(1)}</p>
            <p className="mt-1 text-xs text-text-muted">{globalMcpOutcomeGuidance(provider)}</p>
          </section>
        ))}
      </div> : null}
      <div aria-live="polite" className="space-y-3">
        {busy ? ["claude", "codex"].map((provider) => (
          <GlobalMcpConnectionStatus key={provider} provider={provider as "claude" | "codex"}
            connection={{ outcome: "checking", reason: null }} />
        )) : error ? ["claude", "codex"].map((provider) => (
          <GlobalMcpConnectionStatus key={provider} provider={provider as "claude" | "codex"}
            connection={{ outcome: "failed", reason: "worker_unavailable" }} />
        )) : result?.value.providers.map((provider) => provider.connection ? (
          <GlobalMcpConnectionStatus key={provider.provider} provider={provider.provider}
            connection={provider.connection} />
        ) : null)}
      </div>
      <p className="text-xs text-text-muted">
        Checks use each provider's configured Ticketry connection.
        Ticketry-launched agents keep their run-scoped connection.
      </p>
    </section>
  );
}
