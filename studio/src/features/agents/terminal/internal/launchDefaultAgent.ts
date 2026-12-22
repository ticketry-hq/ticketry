import { invoke, isTauri } from "@tauri-apps/api/core";

import { studioRuntime } from "../../../../runtime";
import { browserChatHostInstalled } from "../../run-host/browserChatHost";
import { clearWorktreeTrustDeferral } from "../../worktrees/worktreeTrustDeferrals";
import { refreshTerminalHoldings } from "../refresh";
import { createDefaultInteractiveTaskLaunch } from "./mutationTransport";

/** The project/module context a browser launch needs to bind its identities. */
export interface DefaultAgentLaunchContext {
  readonly projectId: string;
  readonly moduleId: string;
}

/**
 * The host a person chose for one run: "Run in terminal" after a refusal, or
 * the Run item / Run now host menu (S6). Absent, Rust resolves the stored
 * default (D-9); the page never sends the default itself.
 */
export type ChosenRunHost = "terminal" | "t3_thread";

/**
 * What one Run press did (CDN-3634). With a running chat in the state's
 * folder, Rust sends the state's prompt into that chat (`sent_to_chat`), or
 * sends nothing when the chat already had it since the ticket's latest move
 * (`already_sent`). Otherwise a run started. `agentRunId` is the run the
 * press reached, when the launch path reports it.
 */
export interface RunItemOutcome {
  readonly delivery: "started" | "sent_to_chat" | "already_sent";
  readonly agentRunId: string | null;
}

/** Reads the desktop command's or adapter route's answer. */
function runItemOutcome(answer: unknown): RunItemOutcome {
  const body = (answer ?? {}) as { agent_run_id?: unknown; delivery?: unknown };
  const agentRunId = typeof body.agent_run_id === "string" ? body.agent_run_id : null;
  const delivery =
    body.delivery === "sent_to_chat" || body.delivery === "already_sent"
      ? body.delivery
      : "started";
  // A chat outcome names the chat it reached; without one, treat it as a start.
  return agentRunId === null ? { delivery: "started", agentRunId } : { delivery, agentRunId };
}

/**
 * Desktop launches keep Rust launch-policy resolution behind the Tauri command.
 * In the browser, an adapter running a chat host takes the same Rust path
 * through its Run item route, so the run goes where Rust resolves (D-9);
 * without one every run is a terminal, launched through the model-shaped
 * GraphQL terminal_session_create seam. Either way no caller-supplied
 * provider, model, reasoning, or prompt reaches the run: a default
 * interactive launch belongs to launch authority. Only the Rust path can
 * reach a running chat; the GraphQL terminal launch always starts a run.
 */
export async function launchDefaultAgent(
  issueId: string,
  context?: DefaultAgentLaunchContext,
  host?: ChosenRunHost,
): Promise<RunItemOutcome> {
  clearWorktreeTrustDeferral(issueId);
  if (isTauri()) {
    return runItemOutcome(
      await invoke("desktop_launch_default_coding_agent", host ? { issueId, host } : { issueId }),
    );
  }
  const runItem = studioRuntime().browserRunItem;
  if (runItem && await browserChatHostInstalled()) {
    const outcome = runItemOutcome(await runItem.launch(issueId, host));
    await refreshTerminalHoldings();
    return outcome;
  }
  // No chat host in the adapter: every launch runs on the terminal.
  if (!context) {
    throw new Error(
      "The browser agent launch requires its work item's project and module.",
    );
  }
  const launched = await createDefaultInteractiveTaskLaunch({
    projectId: context.projectId,
    issueId,
    moduleId: context.moduleId,
  });
  return { delivery: "started", agentRunId: launched?.agent_run_id ?? null };
}
