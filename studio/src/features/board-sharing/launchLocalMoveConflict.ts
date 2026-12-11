import type { ChatServerRuntime } from "../../runtime/contract";
import { readAgentRun } from "../agents/status/apolloHolding";
import { launchChatConversation, type ChatLaunchResult } from "../agents/terminal";

export async function launchLocalMoveConflict(
  server: Pick<ChatServerRuntime, "read">,
  runId: string,
  prompt: string,
): Promise<ChatLaunchResult> {
  const run = readAgentRun(runId);
  if (!run?.project_id || !run.task_id) throw new Error("The original chat is unavailable.");
  const answer = await server.read();
  const devices = "environments" in answer ? answer.environments ?? [] : [];
  // Board Move uses this Mac’s saved My T3 Code environment. Never resolve a
  // linked peer or rely on the launch default to choose a device.
  const localAttached = "defaultEnvironmentId" in answer && answer.defaultEnvironmentId &&
    answer.launchMode === "attached" && answer.defaultChatDevice === "attached"
    ? devices.find((device) => device.kind === "attached" &&
        device.environmentId === answer.defaultEnvironmentId && device.status.state === "ready")
    : undefined;
  const localDevice = localAttached ?? devices.find((device) =>
    device.kind === "builtIn" && device.environmentId && device.status.state === "ready",
  );
  const chatEnvironmentId = localDevice?.environmentId;
  return launchChatConversation({
    projectId: run.project_id,
    moduleId: run.module_id,
    prompt: `Ticketry work item ${run.task_id}.\n\n${prompt}`,
    ...(chatEnvironmentId ? { chatEnvironmentId } : {}),
  }, Boolean(chatEnvironmentId), "A local chat device is unavailable.");
}
