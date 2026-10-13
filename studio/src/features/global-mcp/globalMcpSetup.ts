import { useQuery } from "@apollo/client/react";
import { studioRuntime } from "../../runtime";
import type { GlobalMcpSetupResult } from "../../runtime";
import { studioApolloClient } from "../../shared/apollo/client";
import { reportGlobalMcpOnboardingFailure, reportGlobalMcpOnboardingResult } from "./globalMcpOnboardingFeedback";
import {
  LoadGlobalMcpSetupSettingDocument,
  UpdateGlobalMcpSetupSettingDocument,
} from "./generated/globalMcpSetup.documents";

/** The user's answer to the setup offer; undecided installations have none. */
export type GlobalMcpSetupDecision = "accepted" | "skipped";

function decisionFrom(value: unknown): GlobalMcpSetupDecision | null {
  const decision = (value as { decision?: unknown } | null)?.decision;
  return decision === "accepted" || decision === "skipped" ? decision : null;
}

/** The persisted decision, `null` while undecided, `undefined` until read. */
export function useGlobalMcpSetupDecisionQuery() {
  const query = useQuery(LoadGlobalMcpSetupSettingDocument, {
    client: studioApolloClient(),
  });
  return {
    data: query.data
      ? decisionFrom(query.data.global_mcp_setup_setting?.value)
      : undefined,
    error: query.error,
    isPending: query.loading,
    refetch: query.refetch,
  };
}

/**
 * Persist the decision, then ask the desktop to apply an acceptance now. The
 * desktop re-reads the persisted row rather than trusting this call, and
 * startup applies the same row on every later launch, so a failed or absent
 * application only defers registration.
 */
async function persistGlobalMcpSetupDecision(
  decision: GlobalMcpSetupDecision,
): Promise<void> {
  const client = studioApolloClient();
  const { data } = await client.mutate({
    mutation: UpdateGlobalMcpSetupSettingDocument,
    variables: { decision },
  });
  client.writeQuery({
    query: LoadGlobalMcpSetupSettingDocument,
    data: { global_mcp_setup_setting: data!.update_global_mcp_setup_setting },
  });
}

/** Explicit setup/retry shares onboarding's persisted intent and desktop installer. */
export async function installGlobalMcpSetup(): Promise<GlobalMcpSetupResult> {
  await persistGlobalMcpSetupDecision("accepted");
  return applyGlobalMcpSetup();
}

async function applyGlobalMcpSetup(): Promise<GlobalMcpSetupResult> {
  const apply = studioRuntime().applyGlobalMcpSetup;
  if (apply) return apply();
  return developmentResult();
}

/** Read-only rerun uses each provider's configured connection on installed desktop. */
export async function checkGlobalMcpConnections(): Promise<GlobalMcpSetupResult> {
  const check = studioRuntime().checkGlobalMcpConnections;
  return check ? check() : developmentResult();
}

function developmentResult(): GlobalMcpSetupResult {
  return { providers: ["claude", "codex"].map((provider) => ({
    provider: provider as "claude" | "codex",
    outcome: "skipped",
    reason: "development_instance",
    connection: { outcome: "skipped", reason: "development_instance" },
  })) };
}

export async function saveGlobalMcpSetupDecision(
  decision: GlobalMcpSetupDecision,
): Promise<void> {
  await persistGlobalMcpSetupDecision(decision);
  if (decision !== "accepted") return;
  // Persisted acceptance is the readiness boundary; the bounded desktop probe
  // continues independently so an offline provider cannot hold Welcome open.
  void applyGlobalMcpSetup().then(reportGlobalMcpOnboardingResult).catch(reportGlobalMcpOnboardingFailure);
}
