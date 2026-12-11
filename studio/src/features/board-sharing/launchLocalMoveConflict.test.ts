import { expect, it, vi } from "vitest";
import type { ChatServerState } from "../../runtime/chatServerPayload";
import { launchChatConversation } from "../agents/terminal";
import { launchLocalMoveConflict } from "./launchLocalMoveConflict";

vi.mock("../agents/status/apolloHolding", () => ({
  readAgentRun: () => ({ project_id: "project", module_id: "module", task_id: "ticket" }),
}));
vi.mock("../agents/terminal", () => ({
  launchChatConversation: vi.fn(),
}));

const ready = { state: "ready", reason: null, found: null, expected: null } as const;
const prefs: ChatServerState = {
  savedMode: "attached",
  launchMode: "attached",
  defaultChatDevice: "attached",
  defaultEnvironmentId: "my-t3",
  environments: [
    { kind: "attached", environmentId: "other-t3", status: ready, connection: null },
    { kind: "attached", environmentId: "my-t3", status: ready, connection: null },
    { kind: "builtIn", environmentId: "built-in", status: ready, connection: null },
  ],
  connection: null,
  hostStatus: ready,
  blocking: { liveRuns: 0, pendingCleanups: 0 },
  overriddenBy: null,
};

it.each([
  ["my-t3", prefs.environments, "my-t3", true],
  ["unavailable", prefs.environments, "built-in", true],
  ["unavailable", prefs.environments?.filter((device) => device.kind === "attached"), undefined, false],
])("uses a verified local chat device for conflict recovery when default is %s", async (
  defaultEnvironmentId, environments, chatEnvironmentId, hostReady,
) => {
  const server = { read: async () => ({ ...prefs, defaultEnvironmentId, environments }) };
  await launchLocalMoveConflict(server, "source", "Review both Macs.");
  expect(launchChatConversation).toHaveBeenLastCalledWith({
    projectId: "project",
    moduleId: "module",
    prompt: "Ticketry work item ticket.\n\nReview both Macs.",
    ...(chatEnvironmentId ? { chatEnvironmentId } : {}),
  }, hostReady, "A local chat device is unavailable.");
});
