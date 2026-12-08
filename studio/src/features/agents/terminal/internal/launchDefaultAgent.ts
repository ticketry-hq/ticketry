import { invoke, isTauri } from "@tauri-apps/api/core";

import { clearWorktreeTrustDeferral } from "../../worktrees/worktreeTrustDeferrals";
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
 * Desktop launches keep Rust launch-policy resolution behind the Tauri command;
 * browser launches use the model-shaped GraphQL terminal_session_create seam.
 * Either way no caller-supplied provider, model, reasoning, or prompt reaches
 * the run: a default interactive launch belongs to launch authority.
 */
export async function launchDefaultAgent(
  issueId: string,
  context?: DefaultAgentLaunchContext,
  host?: ChosenRunHost,
): Promise<void> {
  clearWorktreeTrustDeferral(issueId);
  if (isTauri()) {
    await invoke("desktop_launch_default_coding_agent", host ? { issueId, host } : { issueId });
    return;
  }
  // The browser has no chat host: every launch there runs on the terminal.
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
