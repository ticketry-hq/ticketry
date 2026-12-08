import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import { CHAT_HOST_READY } from "../../../runtime/chatHostStatusPayload";
import type { ChatHostStatus } from "../../../runtime";
import { StudioApolloProvider } from "../../../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../../../state/clientStore";
import {
  installDesktopGraphQlRuntime,
  terminalSessionReadExecutor,
} from "../../../test/desktopGraphQlRuntime";
import {
  chatHostStatusStore,
  resetChatHostStatusForTests,
  startChatHostStatus,
} from "../../agent-chat/chatHostStatus";
import type { ChatLaunchResult } from "../../agents/terminal";
import { seedModuleLinks } from "../../module-links";
import { useStudioStore } from "../../projects/store";
import { startInstantChangeFlow } from "../../studio/modals/PlanFeature";
import { ApiError } from "../../../shared/api/errors";
import { ConversationComposer } from "./ConversationComposer";
import { IDLE_CHAT_LAUNCH, useConversationComposerStore } from "./conversationComposerStore";
import { CHAT_START_TIMEOUT_MS } from "./useComposerChatLaunch";
import { chatServerStore, resetChatServerForTests } from "../../agent-chat/server-mode/chatServerStore";
import { serverState } from "../../agent-chat/server-mode/chatServerTestHarness";

const fake = vi.hoisted(() => ({
  chatOffered: true,
  launches: [] as Array<{ input: unknown; hostReady: boolean }>,
  answer: null as null | ((result: ChatLaunchResult | Error) => void),
}));

vi.mock("../../agent-chat/chatTabGate", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../agent-chat/chatTabGate")>()),
  chatAvailable: () => fake.chatOffered,
}));

// The chat launch is held open so each test decides its answer; a launch the
// client refuses (host not Ready) still runs the real check.
vi.mock("../../agents/terminal/chatConversationLaunch", async (importOriginal) => {
  const original = await importOriginal<
    typeof import("../../agents/terminal/chatConversationLaunch")
  >();
  return {
    ...original,
    launchChatConversation: vi.fn((input: never, hostReady: boolean, notRunning?: string) => {
      fake.launches.push({ input, hostReady });
      if (!hostReady) return original.launchChatConversation(input, hostReady, notRunning);
      return new Promise<ChatLaunchResult>((resolve, reject) => {
        fake.answer = (result) => result instanceof Error ? reject(result) : resolve(result);
      });
    }),
  };
});

let terminalCreates: Array<Record<string, unknown>> = [];
let savedDefaultHost: string | null = null;
let settingRead: "answer" | "fail" | "hold" = "answer";
let releaseSettingRead = () => {};

function installRuntime() {
  const reads = terminalSessionReadExecutor({
    readTaskTerminalSessions: async () => [],
    readScratchTerminalSessions: async () => [],
    readTaskResumableTerminalSessions: async () => [],
    readScratchResumableTerminalSessions: async () => [],
  });
  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "LoadInstantLaunchSetting") {
      if (settingRead === "fail") throw new Error("settings offline");
      if (settingRead === "hold") {
        await new Promise<void>((resolve) => {
          releaseSettingRead = resolve;
        });
      }
      return {
        instant_launch_setting: {
          __typename: "KeybindingSetting",
          scope: "host",
          key: "instant_launch",
          value: {
            initial_prompt: "",
            auto_close: false,
            ...(savedDefaultHost ? { default_host: savedDefaultHost } : {}),
          },
          updated_at: "2026-12-08T10:00:00Z",
        },
      } as never;
    }
    if (operation === "CreateTerminalSession") {
      terminalCreates.push(variables as Record<string, unknown>);
      return {
        terminal_session: {
          __typename: "AgentTerminalSessions",
          agent_run_id: `instant-run-${terminalCreates.length}`,
          module_id: "module-1",
          scope: "instant",
          doc_rel_path: null,
          created_at: "2026-12-08T10:00:00Z",
          agent_run: {
            __typename: "AgentRuns",
            id: `instant-run-${terminalCreates.length}`,
            agent: "claude",
            launch_state: null,
            launch_model: null,
          },
        },
      } as never;
    }
    return reads(document, variables);
  });
}

function setHost(status: ChatHostStatus): void {
  act(() => chatHostStatusStore.setState({ status }));
}

function renderComposer() {
  return render(
    <StudioApolloProvider>
      <ConversationComposer />
    </StudioApolloProvider>,
  );
}

function hostGroup() {
  return screen.getByRole("radiogroup", { name: "Where the conversation runs" });
}

function typePrompt(text = "Explain the resize flicker") {
  fireEvent.change(
    screen.getByRole("textbox", { name: "First message for the new conversation" }),
    { target: { value: text } },
  );
}

describe("ConversationComposer host select", () => {
  beforeEach(() => {
    fake.chatOffered = true;
    fake.launches = [];
    fake.answer = null;
    terminalCreates = [];
    savedDefaultHost = null;
    settingRead = "answer";
    installRuntime();
    resetChatHostStatusForTests();
    startChatHostStatus();
    seedModuleLinks([{ id: "link-1", moduleId: "module-1", path: "/repos/ticketry" }]);
    useStudioStore.setState({ selectedProjectId: "project-1" });
    useClientStore.setState({ selectedModuleId: "module-1", collapsedStateIds: new Set() });
    useConversationComposerStore.setState({
      open: true,
      draft: "",
      presetHost: null,
      chatLaunch: IDLE_CHAT_LAUNCH,
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    resetChatHostStatusForTests();
  });

  it("Default names the saved host: Terminal for a row saved before Phase 2", async () => {
    renderComposer();
    expect(await screen.findByRole("radio", { name: "Default (Terminal)" }))
      .toHaveAttribute("aria-checked", "true");
  });

  it("Default names the saved host: Chat", async () => {
    savedDefaultHost = "t3_thread";
    renderComposer();
    expect(await screen.findByRole("radio", { name: "Default (Chat)" }))
      .toHaveAttribute("aria-checked", "true");
  });

  it("a failed settings read leaves the default a terminal", async () => {
    settingRead = "fail";
    renderComposer();
    expect(await screen.findByRole("radio", { name: "Default (Terminal)" })).toBeVisible();
  });

  it("Terminal / Chat chosen: arrow keys move the choice and Start sends it", async () => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    await screen.findByRole("radio", { name: "Default (Terminal)" });
    const group = hostGroup();
    screen.getByRole("radio", { name: "Default (Terminal)" }).focus();
    fireEvent.keyDown(group, { key: "ArrowRight" });
    expect(screen.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("radio", { name: "Terminal" })).toHaveFocus();
    fireEvent.keyDown(group, { key: "ArrowRight" });
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("radio", { name: "Terminal" })).toHaveAttribute("tabindex", "-1");

    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(fake.launches).toEqual([{
      input: { projectId: "project-1", moduleId: "module-1", prompt: "Explain the resize flicker" },
      hostReady: true,
    }]);
    expect(terminalCreates).toHaveLength(0);
  });

  it("Terminal chosen launches a terminal Conversation even when the default is Chat", async () => {
    savedDefaultHost = "t3_thread";
    renderComposer();
    await screen.findByRole("radio", { name: "Default (Chat)" });
    fireEvent.click(screen.getByRole("radio", { name: "Terminal" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(terminalCreates[0]).toMatchObject({ kind: "instant", prompt: "Explain the resize flicker" });
    expect(fake.launches).toHaveLength(0);
    expect(useConversationComposerStore.getState().open).toBe(false);
  });

  it("Chat unavailable: Chat stays selectable with a described, visible note", async () => {
    renderComposer();
    await screen.findByRole("radio", { name: "Default (Terminal)" });
    expect(screen.queryByText("Chat host is not running")).toBeNull();
    fireEvent.click(screen.getByRole("radio", { name: "Chat" }));
    const note = screen.getByText("Chat host is not running");
    expect(note).toBeVisible();
    expect(hostGroup()).toHaveAttribute("aria-describedby", note.id);
    setHost(CHAT_HOST_READY);
    expect(screen.queryByText("Chat host is not running")).toBeNull();
  });

  it("Pending: Start reads Starting…, takes no input, keeps focus, and the composer stays open", async () => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    const start = screen.getByRole("button", { name: "Start" });
    start.focus();
    fireEvent.click(start);
    const starting = await screen.findByRole("button", { name: "Starting…" });
    // aria-disabled, not disabled: the pressed button keeps the keyboard.
    expect(starting).toHaveAttribute("aria-disabled", "true");
    expect(starting).toHaveFocus();
    expect(hostGroup()).toHaveAttribute("aria-disabled", "true");
    fireEvent.keyDown(starting, { key: "Enter", metaKey: true });
    fireEvent.click(starting);
    fireEvent.click(screen.getByRole("radio", { name: "Terminal" }));
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
    expect(fake.launches).toHaveLength(1);
    expect(useConversationComposerStore.getState().open).toBe(true);
  });

  it("Pending times out after 30 s: says so, keeps the draft, and the late answer still decides", async () => {
    vi.useFakeTimers();
    setHost(CHAT_HOST_READY);
    renderComposer();
    await act(async () => {});
    fireEvent.click(screen.getByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(screen.getByRole("button", { name: "Starting…" })).toHaveAttribute("aria-disabled", "true");
    act(() => vi.advanceTimersByTime(CHAT_START_TIMEOUT_MS));
    expect(screen.getByRole("status")).toHaveTextContent("has not answered in 30 seconds");
    // The first request is still open: a second Start could make a second chat.
    const startAgain = screen.getByRole("button", { name: "Start" });
    expect(startAgain).toHaveAttribute("aria-disabled", "true");
    fireEvent.keyDown(startAgain, { key: "Enter", metaKey: true });
    fireEvent.click(startAgain);
    expect(fake.launches).toHaveLength(1);
    // Still the text being sent: read-only until the request settles.
    const draft = screen.getByRole("textbox", { name: "First message for the new conversation" });
    expect(draft).toHaveValue("Explain the resize flicker");
    expect(draft).toHaveAttribute("readonly");
    await act(async () => fake.answer?.({ kind: "launched", agentRunId: "chat-run-late" }));
    expect(useConversationComposerStore.getState().open).toBe(false);
  });

  it("Launch refused by the client check: message, focus, draft kept, terminal instead", async () => {
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    const refusal = await screen.findByRole("alert");
    expect(refusal).toHaveTextContent("Chat host is not running");
    await waitFor(() => expect(refusal).toHaveFocus());
    expect(fake.launches).toEqual([expect.objectContaining({ hostReady: false })]);
    expect(useConversationComposerStore.getState().open).toBe(true);
    expect(screen.getByRole("textbox", { name: "First message for the new conversation" }))
      .toHaveValue("Explain the resize flicker");

    fireEvent.click(screen.getByRole("button", { name: "Start in a terminal instead" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(terminalCreates[0]).toMatchObject({ prompt: "Explain the resize flicker" });
    expect(useConversationComposerStore.getState().open).toBe(false);
  });

  it("Launch refused by the server: its message shows and editing clears it", async () => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await act(async () => fake.answer?.({
      kind: "refused",
      refusal: { message: "T3 rejected the launchThread command", offerTerminal: true },
    }));
    expect(await screen.findByRole("alert")).toHaveTextContent("T3 rejected the launchThread command");
    expect(screen.getByRole("button", { name: "Start in a terminal instead" })).toBeVisible();
    typePrompt("Explain the resize flicker, briefly");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it.each([
    ["unconfirmed by the launch", { kind: "unconfirmed", message: "The chat run could not be read." } as const],
    ["thrown past the launch", new ApiError(500, "IPC channel closed", { detail: "IPC channel closed" })],
  ])("a failure that may come after the chat was made offers no terminal (%s)", async (_case, answer) => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await act(async () => fake.answer?.(answer));
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent("The chat may still have started: check Conversations before starting it again.");
    await waitFor(() => expect(notice).toHaveFocus());
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Start in a terminal instead" })).toBeNull();
    expect(screen.getByRole("textbox", { name: "First message for the new conversation" }))
      .toHaveValue("Explain the resize flicker");
    expect(terminalCreates).toHaveLength(0);
  });

  it("closing mid-start: a reopened composer is still Starting…, holds Start and shows the chosen host", async () => {
    setHost(CHAT_HOST_READY);
    const first = renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    fireEvent.keyDown(
      screen.getByRole("textbox", { name: "First message for the new conversation" }),
      { key: "Escape" },
    );
    first.unmount();
    expect(useConversationComposerStore.getState().open).toBe(false);

    act(() => useConversationComposerStore.getState().openComposer());
    renderComposer();
    const starting = await screen.findByRole("button", { name: "Starting…" });
    expect(starting).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("textbox", { name: "First message for the new conversation" }))
      .toHaveAttribute("readonly");
    fireEvent.keyDown(starting, { key: "Enter", metaKey: true });
    fireEvent.click(starting);
    expect(fake.launches).toHaveLength(1);

    // The late success closes the composer that is open now and drops the sent prompt.
    await act(async () => fake.answer?.({ kind: "launched", agentRunId: "chat-run-late" }));
    expect(useConversationComposerStore.getState().open).toBe(false);
    expect(useConversationComposerStore.getState().draft).toBe("");
  });

  it("a success that lands after the composer closed forgets the sent prompt", async () => {
    setHost(CHAT_HOST_READY);
    const view = renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    act(() => useConversationComposerStore.getState().closeComposer());
    view.unmount();
    expect(useConversationComposerStore.getState().draft).toBe("Explain the resize flicker");
    await act(async () => fake.answer?.({ kind: "launched", agentRunId: "chat-run-1" }));
    expect(useConversationComposerStore.getState().draft).toBe("");
    expect(useConversationComposerStore.getState().chatLaunch).toEqual(IDLE_CHAT_LAUNCH);

    act(() => useConversationComposerStore.getState().openComposer());
    renderComposer();
    expect(await screen.findByRole("button", { name: "Start" })).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "First message for the new conversation" })).toHaveValue("");
  });

  it("Default waits for the saved setting: Start is held until it is read, then uses it", async () => {
    savedDefaultHost = "t3_thread";
    settingRead = "hold";
    setHost(CHAT_HOST_READY);
    renderComposer();
    typePrompt();
    const start = screen.getByRole("button", { name: "Start" });
    expect(start).toHaveAttribute("aria-disabled", "true");
    expect(start).toHaveAttribute("title", "Reading the default host…");
    fireEvent.keyDown(start, { key: "Enter", metaKey: true });
    fireEvent.click(start);
    await act(async () => {});
    expect(terminalCreates).toHaveLength(0);
    expect(fake.launches).toHaveLength(0);

    await act(async () => releaseSettingRead());
    await screen.findByRole("radio", { name: "Default (Chat)" });
    expect(screen.getByRole("button", { name: "Start" })).not.toHaveAttribute("aria-disabled");
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(fake.launches).toHaveLength(1);
    expect(terminalCreates).toHaveLength(0);
  });

  it("a choice made while the setting loads needs no default: Terminal starts at once", async () => {
    settingRead = "hold";
    renderComposer();
    fireEvent.click(screen.getByRole("radio", { name: "Terminal" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    await act(async () => releaseSettingRead());
  });

  it("the agent select keeps focus while a chat starts from it: aria-disabled, changes ignored", async () => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    const agent = screen.getByRole("combobox", { name: "Agent for the new conversation" });
    agent.focus();
    fireEvent.keyDown(agent, { key: "Enter", metaKey: true });
    expect(fake.launches).toHaveLength(1);
    // Native disabled would drop the focused select's keyboard to the page.
    expect(agent).not.toBeDisabled();
    expect(agent).toHaveAttribute("aria-disabled", "true");
    expect(agent).toHaveFocus();
    fireEvent.change(agent, { target: { value: "codex" } });
    expect(agent).toHaveValue("");
  });

  it("Launched: the composer closes and forgets the draft", async () => {
    setHost(CHAT_HOST_READY);
    renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await act(async () => fake.answer?.({ kind: "launched", agentRunId: "chat-run-1" }));
    expect(useConversationComposerStore.getState().open).toBe(false);
  });

  it("Launch refused while a chat-server switch waits for a restart says so (plan D17)", async () => {
    chatServerStore.setState({ answer: serverState({ savedMode: "attached", launchMode: "builtIn" }) });
    try {
      renderComposer();
      fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
      typePrompt();
      fireEvent.click(screen.getByRole("button", { name: "Start" }));
      const refusal = await screen.findByRole("alert");
      expect(refusal).toHaveTextContent("Restart Ticketry to finish switching chat servers.");
      expect(screen.getByRole("button", { name: "Start in a terminal instead" })).toBeInTheDocument();
    } finally {
      resetChatServerForTests();
    }
  });

  it("a refusal that arrives after the composer closed is not lost", async () => {
    const { useModalStore } = await import("../../../app/modal/modalStore");
    setHost(CHAT_HOST_READY);
    const view = renderComposer();
    fireEvent.click(await screen.findByRole("radio", { name: "Chat" }));
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    view.unmount();
    await act(async () => fake.answer?.({
      kind: "refused",
      refusal: { message: "Chat host is not running", offerTerminal: true },
    }));
    expect(useModalStore.getState().modalStack.at(-1)).toMatchObject({
      type: "notify-user",
      payload: expect.objectContaining({ title: "Conversation did not start" }),
    });
  });

  it("Escape closes the composer and returns focus to its opener", async () => {
    const opener = document.createElement("button");
    document.body.append(opener);
    opener.focus();
    renderComposer();
    await screen.findByRole("radio", { name: "Default (Terminal)" });
    fireEvent.keyDown(
      screen.getByRole("textbox", { name: "First message for the new conversation" }),
      { key: "Escape" },
    );
    expect(useConversationComposerStore.getState().open).toBe(false);
    expect(opener).toHaveFocus();
    opener.remove();
  });

  it("Hidden: a build without chat has no host select and launches a terminal", async () => {
    fake.chatOffered = false;
    savedDefaultHost = "t3_thread";
    renderComposer();
    await act(async () => {});
    expect(screen.queryByRole("radiogroup", { name: "Where the conversation runs" })).toBeNull();
    typePrompt();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(fake.launches).toHaveLength(0);
  });

  it("a no-prompt entry with a Chat default opens the composer preset to Chat", async () => {
    savedDefaultHost = "t3_thread";
    useConversationComposerStore.setState({ open: false, presetHost: null });
    startInstantChangeFlow();
    await waitFor(() => expect(useConversationComposerStore.getState().open).toBe(true));
    expect(useConversationComposerStore.getState().presetHost).toBe("t3_thread");
    renderComposer();
    expect(await screen.findByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
    expect(terminalCreates).toHaveLength(0);
    expect(fake.launches).toHaveLength(0);
  });

  it("a no-prompt entry with a Terminal default launches at once, as before", async () => {
    useConversationComposerStore.setState({ open: false, presetHost: null });
    startInstantChangeFlow();
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(terminalCreates[0]).not.toHaveProperty("prompt");
    expect(useConversationComposerStore.getState().open).toBe(false);
  });
});
