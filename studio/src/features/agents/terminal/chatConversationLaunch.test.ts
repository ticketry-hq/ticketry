import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../../shared/api/errors";
import { useClientStore } from "../../../state/clientStore";
import { readStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import { TEMP_TASK_ID } from "../types";
import { launchChatConversation, resolveRunHost } from "./chatConversationLaunch";
import { scratchBucketId } from "./internal/sessionStore";

const transport = vi.hoisted(() => ({
  create: vi.fn(async (_input: unknown): Promise<{ agentRunId: string }> => ({ agentRunId: "chat-run-1" })),
}));

vi.mock("./internal/chatConversationTransport", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./internal/chatConversationTransport")>()),
  createChatConversation: transport.create,
}));

const input = { projectId: "project-1", moduleId: "module-1", prompt: "Explain the flicker" };
const bucket = scratchBucketId("module-1");

describe("launchChatConversation", () => {
  beforeEach(() => {
    transport.create.mockClear();
    useClientStore.setState({ selectedTaskId: "story-1", workspaces: {} });
  });

  it("selects the new chat's tab in the module's Conversations and remembers it", async () => {
    expect(await launchChatConversation(input, true))
      .toEqual({ kind: "launched", agentRunId: "chat-run-1" });
    const workspace = useClientStore.getState();
    expect(workspace.selectedTaskId).toBe(TEMP_TASK_ID);
    expect(workspace.workspaces[bucket]).toMatchObject({ active: "chat", activeChatRunId: "chat-run-1" });
    expect(readStudioWorkspaceTarget(bucket)).toEqual({ kind: "chat", agentRunId: "chat-run-1" });
  });

  it("refuses before writing when the chat host is not ready", async () => {
    expect(await launchChatConversation(input, false)).toEqual({
      kind: "refused",
      refusal: { message: "Chat host is not running", offerTerminal: true },
    });
    expect(transport.create).not.toHaveBeenCalled();
  });

  it("reads the server's chat_host_unavailable as the same refusal and rethrows other errors", async () => {
    transport.create.mockRejectedValueOnce(
      new ApiError(503, "chat host unavailable", { code: "chat_host_unavailable" }),
    );
    expect(await launchChatConversation(input, true)).toMatchObject({ kind: "refused" });
    transport.create.mockRejectedValueOnce(new Error("T3 rejected launchThread"));
    await expect(launchChatConversation(input, true)).rejects.toThrow("T3 rejected launchThread");
  });
});

describe("resolveRunHost", () => {
  it("prefers the composer's choice, then the default, then a terminal", () => {
    expect(resolveRunHost("terminal", "t3_thread", true)).toBe("terminal");
    expect(resolveRunHost(null, "t3_thread", true)).toBe("t3_thread");
    expect(resolveRunHost(null, undefined, true)).toBe("terminal");
  });

  it("ignores both in a build without chat", () => {
    expect(resolveRunHost("t3_thread", "t3_thread", false)).toBe("terminal");
  });
});
