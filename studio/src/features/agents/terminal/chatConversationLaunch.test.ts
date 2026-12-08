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

  it("reads the server's chat_host_unavailable as the same refusal", async () => {
    transport.create.mockRejectedValueOnce(
      new ApiError(503, "chat host unavailable", { code: "chat_host_unavailable" }),
    );
    expect(await launchChatConversation(input, true)).toEqual({
      kind: "refused",
      refusal: { message: "Chat host is not running", offerTerminal: true },
    });
  });

  it("words both refusals as the caller says, for an attached launch or a pending switch", async () => {
    const t3 = "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.";
    expect(await launchChatConversation(input, false, t3))
      .toEqual({ kind: "refused", refusal: { message: t3, offerTerminal: true } });
    transport.create.mockRejectedValueOnce(
      new ApiError(503, "chat host unavailable", { code: "chat_host_unavailable" }),
    );
    expect(await launchChatConversation(input, true, t3))
      .toEqual({ kind: "refused", refusal: { message: t3, offerTerminal: true } });
  });

  it.each([
    ["chat_launch_rejected", "T3 rejected launchThread"],
    ["invalid_input", "A chat needs a first message."],
    ["chat_provider_unsupported", "Chat cannot run gemini."],
  ])("offers a terminal only for a failure known to come before any write (%s)", async (code, detail) => {
    transport.create.mockRejectedValueOnce(new ApiError(422, detail, { code, detail }));
    expect(await launchChatConversation(input, true)).toEqual({
      kind: "refused",
      refusal: { message: detail, offerTerminal: true },
    });
  });

  it.each([
    ["chat_launch_failed", new ApiError(422, "The chat run could not be read.", {
      code: "chat_launch_failed",
      detail: "The chat run could not be read.",
    })],
    ["an unknown transport error", new Error("IPC channel closed")],
  ])("a failure that may come after the run was written is unconfirmed (%s)", async (_case, error) => {
    transport.create.mockRejectedValueOnce(error);
    const result = await launchChatConversation(input, true);
    expect(result).toMatchObject({ kind: "unconfirmed" });
    expect(result).not.toHaveProperty("refusal");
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
