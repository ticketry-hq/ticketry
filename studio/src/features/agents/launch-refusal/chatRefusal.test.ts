import { describe, expect, it } from "vitest";
import { chatHostInstallStore } from "../../agent-chat/chatHostInstall";
import { installStatus } from "../../../test/chatHostInstallFixture";
import { chatServerStore, resetChatServerForTests } from "../../agent-chat/server-mode/chatServerStore";
import { serverState } from "../../agent-chat/server-mode/chatServerTestHarness";
import { chatRefusalFor, launchRefusalCode, LIVE_CHAT_INCUMBENT_MESSAGE } from "./chatRefusal";

describe("chat refusals", () => {
  it("says why without naming a provider and offers only ways out that can pass", () => {
    expect(chatRefusalFor("chat_host_unavailable")).toMatchObject({
      message: "Chat host is not running.",
      actions: ["retry", "run_in_terminal"],
      previousRunId: null,
    });
    expect(chatRefusalFor("chat_provider_unsupported")).toMatchObject({
      message: "Chat runs only Claude and Codex agents; this stage uses another provider.",
      actions: ["run_in_terminal"],
    });
    expect(chatRefusalFor("chat_profile_unsupported")).toMatchObject({
      message: "This stage uses a Codex profile, which Chat cannot run.",
      actions: ["run_in_terminal"],
    });
    expect(chatRefusalFor("previous_run_unconfirmed")).toMatchObject({
      message: "The previous agent's chat has not confirmed it stopped. Try again shortly.",
      actions: ["retry"],
    });
    expect(chatRefusalFor("previous_agent_not_ended")).toBeNull();
    expect(chatRefusalFor(null)).toBeNull();
  });

  it("names T3 Code in an attached launch, with the same ways out and no restart", () => {
    expect(chatRefusalFor("chat_host_unavailable", { attached: true })).toEqual({
      code: "chat_host_unavailable",
      message: "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.",
      actions: ["retry", "run_in_terminal"],
      previousRunId: null,
    });
    expect(chatRefusalFor("chat_host_unavailable", { attached: false })?.message).toBe("Chat host is not running.");
    // Other refusals are not about the server.
    expect(chatRefusalFor("chat_provider_unsupported", { attached: true })?.message)
      .toBe("Chat runs only Claude and Codex agents; this stage uses another provider.");
  });

  it("asks for a restart while a chat-server switch waits for one, offering only Run in terminal (plan D17)", () => {
    expect(chatRefusalFor("chat_host_unavailable", { attached: true, switchPending: true })).toEqual({
      code: "chat_host_unavailable",
      message: "Restart Ticketry to finish switching chat servers.",
      actions: ["run_in_terminal"],
      previousRunId: null,
    });
    expect(chatRefusalFor("chat_host_unavailable", { attached: false, switchPending: true })?.message)
      .toBe("Restart Ticketry to finish switching chat servers.");
    // Other refusals are not about the switch.
    expect(chatRefusalFor("chat_provider_unsupported", { switchPending: true })?.message)
      .toBe("Chat runs only Claude and Codex agents; this stage uses another provider.");
  });

  it("reads a pending switch from the chat-server row when the caller does not say", () => {
    chatServerStore.setState({
      answer: serverState({ savedMode: "attached", launchMode: "builtIn" }),
      readRefusal: null, reading: false, notice: null,
    });
    try {
      expect(chatRefusalFor("chat_host_unavailable")?.message).toBe("Restart Ticketry to finish switching chat servers.");
      // An environment setting that decides the launch mode is not a switch.
      chatServerStore.setState({
        answer: serverState({ savedMode: "attached", launchMode: "builtIn", overriddenBy: "TICKETRY_T3_EXECUTABLE" }),
      });
      expect(chatRefusalFor("chat_host_unavailable")?.message).toBe("Chat host is not running.");
    } finally {
      resetChatServerForTests();
    }
  });

  it("reads an attached launch from the install row when the caller does not say", () => {
    chatHostInstallStore.setState({ status: installStatus("attached") });
    try {
      expect(chatRefusalFor("chat_host_unavailable")?.message).toMatch(/^T3 Code is not running/);
    } finally {
      chatHostInstallStore.setState({ status: null });
    }
  });

  it("offers only ending a live chat run that no chat host can stop", () => {
    const fromDetail = chatRefusalFor("chat_host_unavailable", {
      detail: "run-7: live, no chat host installed",
    });
    expect(fromDetail).toEqual({
      code: "chat_host_unavailable",
      message: LIVE_CHAT_INCUMBENT_MESSAGE,
      actions: ["end_previous_run"],
      previousRunId: "run-7",
    });
    // A bare code (Run item, Run now) with a live chat run on the ticket.
    expect(chatRefusalFor("chat_host_unavailable", { liveChatRunId: "run-8" }))
      .toMatchObject({ actions: ["end_previous_run"], previousRunId: "run-8" });
    // A live chat run does not change any other refusal.
    expect(chatRefusalFor("chat_provider_unsupported", { liveChatRunId: "run-8" }))
      .toMatchObject({ actions: ["run_in_terminal"], previousRunId: null });
  });

  it("reads the code from a desktop string or a refusal body", () => {
    expect(launchRefusalCode("chat_host_unavailable")).toBe("chat_host_unavailable");
    expect(launchRefusalCode({ body: { code: "chat_profile_unsupported" } }))
      .toBe("chat_profile_unsupported");
    expect(launchRefusalCode(new Error("boom"))).toBeNull();
  });

  it("offers Run in terminal when the chat host refused the thread, never Retry", () => {
    expect(chatRefusalFor("chat_launch_rejected")).toMatchObject({
      actions: ["run_in_terminal"],
    });
  });

  it("says the running chat refused a Run press's prompt and offers Run in terminal", () => {
    expect(chatRefusalFor("chat_follow_up_rejected")).toMatchObject({
      message: "The running chat refused this state's prompt.",
      actions: ["run_in_terminal"],
    });
  });

  it("offers Run in terminal for a host start failure only when the run was a chat run", () => {
    expect(chatRefusalFor("terminal_runtime_start_failed")).toBeNull();
    expect(chatRefusalFor("terminal_runtime_start_failed", { chatRun: false })).toBeNull();
    expect(chatRefusalFor("terminal_runtime_start_failed", { chatRun: true })).toMatchObject({
      code: "terminal_runtime_start_failed",
      actions: ["run_in_terminal"],
      previousRunId: null,
    });
  });
});
