import { isChatHostedRun } from "../../status/holdingRunHost";
import type { RunRecord } from "../../status";

/** A chat run lives on the chat host and has no tmux session to attach. */
export class ChatRunAttachRefused extends Error {
  constructor(readonly agentRunId: string) {
    super(`run ${agentRunId} is a chat run and has no terminal to attach`);
    this.name = "ChatRunAttachRefused";
  }
}

/** Refuses to attach a terminal tab to a chat-hosted run. */
export function assertTerminalHostedRun(run: Pick<RunRecord, "agent_run_id" | "host">): void {
  if (isChatHostedRun(run)) throw new ChatRunAttachRefused(run.agent_run_id);
}
