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
 * Desktop launches keep Rust launch-policy resolution behind the Tauri command.
 * In the browser, an adapter running a chat host takes the same Rust path
 * through its Run item route, so the run goes where Rust resolves (D-9);
 * without one every run is a terminal, launched through the model-shaped
 * GraphQL terminal_session_create seam. Either way no caller-supplied
 * provider, model, reasoning, or prompt reaches the run: a default
 * interactive launch belongs to launch authority.
 */
export async function launchDefaultAgent(
  issueId: string,
  context?: DefaultAgentLaunchContext,
  host?: ChosenRunHost,
  chatEnvironmentId?: string,
): Promise<void> {
  clearWorktreeTrustDeferral(issueId);
  if (isTauri()) {
    await invoke("desktop_launch_default_coding_agent", {
      issueId,
      ...(host ? { host } : {}),
      ...(chatEnvironmentId ? { chatEnvironmentId } : {}),
    });
    return;
  }
  const runItem = studioRuntime().browserRunItem;
  if (runItem && await browserChatHostInstalled()) {
    await runItem.launch(issueId, host);
    await refreshTerminalHoldings();
    return;
  }
  // No chat host in the adapter: every launch runs on the terminal.
  if (!context) {
    throw new Error(
      "The browser agent launch requires its work item's project and module.",
    );
  }
  await createDefaultInteractiveTaskLaunch({
    projectId: context.projectId,
    issueId,
    moduleId: context.moduleId,
  });
}
