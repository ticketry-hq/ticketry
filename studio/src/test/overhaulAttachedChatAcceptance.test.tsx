import type { ChatDevice, ChatServerState } from "../runtime/chatServerPayload";
import { ChatServerBlock } from "../features/agent-chat/server-mode";
import { resetChatServerForTests } from "../features/agent-chat/server-mode/chatServerStore";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { ChatHostInstallPanel } from "../features/agent-chat/ChatHostInstallPanel";
import { resetChatHostInstallForTests } from "../features/agent-chat/chatHostInstall";
import { resetChatHostStatusForTests } from "../features/agent-chat/chatHostStatus";
import { ChatTabBody } from "../features/agent-chat/ChatTabBody";
import { resetChatEndpointForTests } from "../features/agent-chat/chatEndpoint";
import { resetChatOverlayForTests } from "../features/agent-chat/useChatOverlayOcclusion";
import { resetChatViewStateForTests } from "../features/agent-chat/useChatViewState";
import { nameChatDevices } from "../features/agent-chat/server-mode/useChatDeviceChoices";
import { HostChoice } from "../features/agent-start/StartChoices";
import type { AgentStart } from "../features/agent-start/useAgentStart";
import { useRunHostOverride } from "../features/agents/run-host";
import { ConversationComposer } from "../features/conversations/composer/ConversationComposer";
import {
  IDLE_CHAT_LAUNCH,
  useConversationComposerStore,
} from "../features/conversations/composer/conversationComposerStore";
import { seedModuleLinks } from "../features/module-links";
import { useStudioStore } from "../features/projects/store";
import { DefaultHostControl } from "../features/settings/instant/DefaultHostControl";
import { initializeStudioRuntime, studioRuntime, type AgentChatStateEvent, type ChatHostStatus } from "../runtime";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../state/clientStore";
import {
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
} from "./chatHostInstallFixture";
import { installDesktopGraphQlRuntime, terminalSessionReadExecutor } from "./desktopGraphQlRuntime";

// Acceptance for an attached launch (Phase 6 S7): Ticketry uses the person's
// own T3 Code server, so the install status reads `attached` and nothing is
// installed. Chat is offered by the host alone, no install state or Download
// appears, and a T3 Code that does not answer is named as T3 Code with Check
// again, never Restart chat host. The desktop is faked at the runtime
// boundary: nothing is dialled, no t3 runs, and the only origin below is a
// fake one in the stand-in range.

const FAKE_ORIGIN = "http://127.0.0.1:47341";
const NOT_RUNNING = "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.";

const tauri = vi.hoisted(() => ({ desktop: false }));
vi.mock("@tauri-apps/api/core", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@tauri-apps/api/core")>()),
  isTauri: () => tauri.desktop,
}));

const status = (state: ChatHostStatus["state"], reason: string | null = null): ChatHostStatus => ({
  state, reason, found: null, expected: null,
});
const READY = status("ready");
const UNREACHABLE = status("unreachable");

function installGraphQl(createChat?: (variables: unknown) => void) {
  const reads = terminalSessionReadExecutor({
    readTaskTerminalSessions: async () => [],
    readScratchTerminalSessions: async () => [],
    readTaskResumableTerminalSessions: async () => [],
    readScratchResumableTerminalSessions: async () => [],
  });
  installDesktopGraphQlRuntime(async (document, variables) => {
    if (documentOperationName(document) === "CreateAgentRun" && createChat) {
      createChat(variables);
      return { agent_run_create: { id: "chat-1", agent: "codex", host: "t3_thread", status: "starting" } } as never;
    }
    if (documentOperationName(document) === "LoadInstantLaunchSetting") {
      return {
        instant_launch_setting: {
          __typename: "KeybindingSetting",
          scope: "host",
          key: "instant_launch",
          value: { initial_prompt: "", auto_close: false, default_host: "t3_thread" },
          updated_at: "2026-12-09T10:00:00Z",
        },
      } as never;
    }
    return reads(document, variables);
  });
}

async function flush() {
  await act(async () => {
    for (let tick = 0; tick < 6; tick += 1) await Promise.resolve();
  });
}

/** An attached launch's desktop: install `attached`, host `host`, chat views, a fake origin. */
function attachedDesktop(host: ChatHostStatus) {
  const fakes = installChatHostRuntime(fakeInstallRuntime(installStatus("attached")), host);
  const agentChat = studioRuntime().agentChat!;
  let viewStateListener: ((event: AgentChatStateEvent) => void) | undefined;
  const views = {
    select: vi.fn(async (_runId: string, _selection: number) => {}),
    place: vi.fn(async () => {}),
    deselect: vi.fn(async () => {}),
    setOverlay: vi.fn(async () => {}),
    focus: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    subscribeState: vi.fn(async (listener: (event: AgentChatStateEvent) => void) => {
      viewStateListener = listener;
      return () => { viewStateListener = undefined; };
    }),
  };
  initializeStudioRuntime({
    ...studioRuntime(),
    agentChat: {
      ...agentChat,
      endpoint: async () => ({ origin: FAKE_ORIGIN, environmentId: "env-1", threads: {} }),
      views: views as never,
    },
  });
  return { ...fakes, views, emitView: (event: AgentChatStateEvent) => viewStateListener?.(event) };
}

function openComposer() {
  seedModuleLinks([{ id: "link-1", moduleId: "module-1", path: "/repos/ticketry" }]);
  useStudioStore.setState({ selectedProjectId: "project-1" });
  useClientStore.setState({ selectedModuleId: "module-1", collapsedStateIds: new Set() });
  useConversationComposerStore.setState({ open: true, draft: "", presetHost: null, chatLaunch: IDLE_CHAT_LAUNCH });
  render(
    <StudioApolloProvider>
      <ConversationComposer />
    </StudioApolloProvider>,
  );
}

/** The start box's "Where it runs", on one unshared Mac, with this desktop's own chat devices. */
function WhereItRuns({ onChoose = () => {} }: { onChoose?: (host: string, environmentId?: string) => void }) {
  const override = useRunHostOverride();
  if (!override.offered) return null;
  const { chatDevices } = override;
  const start = {
    plan: { host: "t3_thread", chatOnly: null, mac: { isLocal: true } },
    draft: {}, starting: undefined, chatOffered: true, chatNote: override.chatNote,
    devices: chatDevices && nameChatDevices(chatDevices) ? chatDevices : null,
    chooseHost: onChoose,
  };
  return <HostChoice start={start as unknown as AgentStart} />;
}

/** No install state, panel, note or Download anywhere on the page. */
function expectNoInstallSurface() {
  expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
  expect(screen.queryByTestId("chat-host-install-note")).toBeNull();
  expect(screen.queryByTestId("chat-host-install-action")).toBeNull();
  expect(screen.queryByRole("button", { name: /Download|Resume download|Finish installing|Reinstall/ })).toBeNull();
  expect(document.body.textContent).not.toMatch(/not installed|Download chat host|installs no chat host/);
}

describe("overhaul acceptance — an attached launch (the person's own T3 Code)", () => {
  beforeEach(() => {
    tauri.desktop = false;
    vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      { left: 0, top: 0, right: 400, bottom: 300, width: 400, height: 300, x: 0, y: 0 } as DOMRect,
    );
    installGraphQl();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
  });

  afterEach(() => {
    cleanup();
    resetChatServerForTests();
    resetChatViewStateForTests();
    resetChatOverlayForTests();
    resetChatEndpointForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.restoreAllMocks();
  });

  it("[overhaul-949] manages each device immediately and retries launch on the explicitly chosen device", async () => {
    tauri.desktop = true;
    const { views, emitView, restartHost } = attachedDesktop(UNREACHABLE);
    const builtIn: ChatDevice = { kind: "builtIn", environmentId: "env-built-in", status: READY, connection: null };
    const attached: ChatDevice = {
      kind: "attached", environmentId: "env-attached", status: READY,
      connection: { serverVersion: "0.1.14", protocol: 1, expiresAt: "2030-12-09T10:00:00Z" },
    };
    let state: ChatServerState = {
      savedMode: "builtIn", launchMode: "builtIn", connection: null, hostStatus: READY,
      blocking: { liveRuns: 0, pendingCleanups: 0 }, overriddenBy: null,
      environments: [builtIn, attached], defaultChatDevice: "builtIn",
    };
    let changed: undefined | (() => void);
    const setMode = vi.fn(async (mode: "builtIn" | "attached") => {
      state = { ...state, defaultChatDevice: mode, defaultEnvironmentId: mode === "attached" ? "env-attached" : null };
      return state;
    });
    const disconnect = vi.fn(async () => ({
      refused: "workBlocks" as const, blocking: { liveRuns: 1, pendingCleanups: 0 },
    }));
    const check = vi.fn(async () => state);
    const onChoose = vi.fn();
    const runtime = studioRuntime();
    initializeStudioRuntime({
      ...runtime,
      agentChat: {
        ...runtime.agentChat!,
        server: {
          read: async () => state,
          connect: async () => state,
          setMode,
          disconnect,
          check,
          subscribeDevices: async (listener) => {
            changed = listener;
            return () => { changed = undefined; };
          },
        },
      },
    });
    render(
      <StudioApolloProvider>
        <ChatServerBlock />
        <WhereItRuns onChoose={onChoose} />
        <ChatTabBody runId="chat-on-built-in" selected hosted />
      </StudioApolloProvider>,
    );
    const installed = await screen.findByRole("region", { name: "Built into Ticketry" });
    const attachedRow = screen.getByRole("region", { name: "My T3 Code" });
    expect(within(installed).getByText("Ready")).toBeVisible();
    expect(within(attachedRow).getByText("Connected · T3 Code 0.1.14")).toBeVisible();
    fireEvent.click(within(attachedRow).getByRole("button", { name: "Make My T3 Code the default" }));
    await waitFor(() => expect(within(attachedRow).getByText("Default on this Mac")).toBeVisible());
    expect(setMode).toHaveBeenCalledWith("attached", "env-attached");
    expect(screen.queryByText(/Restart Ticketry/)).toBeNull();

    fireEvent.click(within(attachedRow).getByRole("button", { name: "Disconnect" }));
    expect(within(attachedRow).getByRole("button", { name: "Keep" })).toHaveFocus();
    fireEvent.click(within(attachedRow).getByRole("button", { name: "Disconnect" }));
    await waitFor(() => expect(within(attachedRow).getByText("End the live chat on this device first.")).toBeVisible());
    expect(disconnect).toHaveBeenCalledWith("env-attached");
    expect(within(installed).getByText("Ready")).toBeVisible();

    await act(async () => {
      state = { ...state, environments: [builtIn, { ...attached, status: status("failed", "signInExpired") }] };
      changed?.();
    });
    expect(within(attachedRow).getByRole("button", { name: "Reconnect T3 Code" })).toBeVisible();
    fireEvent.click(within(attachedRow).getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(check).toHaveBeenCalledWith("env-attached"));

    const caret = screen.getByRole("button", { name: "Runs in chat · My T3 Code" });
    fireEvent.keyDown(caret, { key: "ArrowUp" });
    const expired = screen.getByRole("menuitemradio", { name: "In chat · My T3 Code" });
    expect(expired).toHaveFocus();
    expect(expired).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(expired);
    expect(onChoose).not.toHaveBeenCalled();
    fireEvent.keyDown(expired, { key: "ArrowUp" });
    const builtInChoice = screen.getByRole("menuitemradio", { name: "In chat · Built into Ticketry" });
    expect(builtInChoice).toHaveFocus();
    fireEvent.click(builtInChoice);
    expect(onChoose).toHaveBeenCalledWith("t3_thread", "env-built-in");
    expect(caret).toHaveFocus();

    await act(async () => {
      state = {
        ...state, defaultChatDevice: "builtIn", defaultEnvironmentId: null,
        environments: [builtIn, { kind: "attached", status: status("off"), connection: null, environmentId: null }],
      };
      changed?.();
    });
    fireEvent.click(caret);
    const genericChat = screen.getByRole("menuitemradio", { name: "In chat" });
    expect(genericChat).toBeVisible();
    fireEvent.click(genericChat);
    expect(onChoose).toHaveBeenLastCalledWith("t3_thread");

    await act(async () => {
      state = {
        ...state, defaultChatDevice: "attached", defaultEnvironmentId: "absent-device1",
        environments: [builtIn, attached],
      };
      changed?.();
    });
    fireEvent.click(caret);
    const menu = screen.getByRole("menu", { name: "Where it runs" });
    const absent = within(menu).getByRole("menuitemradio", { name: "In chat · My T3 Code · -device1" });
    expect(absent).toHaveAttribute("aria-disabled", "true");
    expect(within(menu).getByRole("menuitemradio", { name: "In chat · My T3 Code" })).not.toHaveAttribute("aria-disabled");
    fireEvent.keyDown(absent, { key: "Escape" });
    await waitFor(() => expect(views.select).toHaveBeenCalled());
    const selection = views.select.mock.calls.at(-1)?.[1] ?? 0;
    const body = screen.getByTestId("agent-chat-body");
    act(() => emitView({ runId: "chat-on-built-in", state: "live", selection }));
    await waitFor(() => expect(within(body).queryByTestId("agent-chat-state")).toBeNull());
    act(() => emitView({ runId: "chat-on-built-in", state: "host-unreachable", selection }));
    fireEvent.click(within(body).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(views.select).toHaveBeenCalledTimes(2));
    expect(restartHost).not.toHaveBeenCalled();
  });

  it("overhaul-949: the composer holds its prompt when the chosen environment expires and sends an explicit retry", async () => {
    tauri.desktop = true;
    const create = vi.fn();
    installGraphQl(create);
    attachedDesktop(READY);
    const builtIn: ChatDevice = { kind: "builtIn", environmentId: "env-built-in", status: READY, connection: null };
    const attached: ChatDevice = {
      kind: "attached", environmentId: "env-attached", status: READY,
      connection: { serverVersion: "0.1.14", protocol: 1, expiresAt: "2030-12-09T10:00:00Z" },
    };
    let state: ChatServerState = {
      savedMode: "builtIn", launchMode: "builtIn", connection: null, hostStatus: READY,
      blocking: { liveRuns: 0, pendingCleanups: 0 }, overriddenBy: null,
      environments: [builtIn, attached], defaultChatDevice: "builtIn",
    };
    let notify: undefined | (() => void);
    const runtime = studioRuntime();
    initializeStudioRuntime({
      ...runtime,
      agentChat: {
        ...runtime.agentChat!,
        server: {
          read: async () => state,
          connect: async () => state,
          setMode: async () => state,
          disconnect: async () => ({ server: state, removedRunServers: true }),
          subscribeDevices: async (listener) => {
            notify = listener;
            return () => { notify = undefined; };
          },
        },
      },
    });
    openComposer();
    const device = await screen.findByRole("combobox", { name: "Chat device" });
    fireEvent.change(device, { target: { value: "env-attached" } });
    const prompt = screen.getByRole("textbox", { name: "First message for the new conversation" });
    fireEvent.change(prompt, { target: { value: "Keep this prompt" } });
    await act(async () => {
      state = { ...state, environments: [builtIn, { ...attached, status: status("failed", "signInExpired") }] };
      notify?.();
    });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/My T3 Code:.*sign-in/);
    expect(prompt).toHaveValue("Keep this prompt");
    expect(create).not.toHaveBeenCalled();
    fireEvent.change(device, { target: { value: "env-built-in" } });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(create).toHaveBeenCalledWith(expect.objectContaining({
      input: expect.objectContaining({ chatEnvironmentId: "env-built-in", prompt: "Keep this prompt" }),
    })));
  });

  it("[overhaul-946] with T3 Code Ready and nothing installed, the composer offers Chat and shows no install state", async () => {
    attachedDesktop(READY);
    openComposer();
    await flush();
    const group = await screen.findByRole("radiogroup", { name: "Where the conversation runs" });
    expect(within(group).getByRole("radio", { name: "Chat" })).toBeVisible();
    await waitFor(() => expect(within(group).getByRole("radio", { name: "Default (Chat)" })).toBeVisible());
    expect(screen.queryByTestId("t3-code-note")).toBeNull();
    // Chat is usable: no note describes the choice (the install would have).
    expect(group).not.toHaveAttribute("aria-describedby");
    expect(screen.getByRole("button", { name: "Start" })).not.toHaveAttribute("aria-disabled");
    expectNoInstallSurface();
  });

  it("overhaul-946: with T3 Code Ready and nothing installed, the start box offers chat", async () => {
    tauri.desktop = true;
    attachedDesktop(READY);
    render(
      <StudioApolloProvider>
        <WhereItRuns />
      </StudioApolloProvider>,
    );
    await flush();
    const caret = await screen.findByRole("button", { name: "Runs in chat" });
    fireEvent.click(caret);
    const chat = await screen.findByRole("menuitemradio", { name: "In chat" });
    expect(chat).not.toHaveAttribute("aria-disabled");
    expect(chat.textContent).not.toMatch(/not running|T3 Code/);
    expectNoInstallSurface();
  });

  it("overhaul-946: with T3 Code Ready and nothing installed, Default host offers Chat and Settings shows no Chat host panel", async () => {
    attachedDesktop(READY);
    render(
      <>
        <DefaultHostControl saved="t3_thread" loading={false} loadError={null} onRetryLoad={() => {}} />
        <ChatHostInstallPanel />
      </>,
    );
    await flush();
    const group = screen.getByRole("radiogroup", { name: "New agents start in" });
    expect(within(group).getByRole("radio", { name: "Chat" })).toBeChecked();
    expect(document.body.textContent).not.toMatch(/Chat needs the chat host|not running/);
    expectNoInstallSurface();
  });

  it("overhaul-946: when T3 Code does not answer, the chat tab says so and Check again only checks", async () => {
    const { restartHost } = attachedDesktop(UNREACHABLE);
    render(<ChatTabBody runId="chat-1" selected hosted />);
    await flush();
    const line = screen.getByTestId("agent-chat-state");
    expect(line).toHaveAttribute("data-state", "host-unreachable");
    expect(line).toHaveTextContent(`${NOT_RUNNING} The agent may still be running.`);
    expect(document.body.textContent).not.toMatch(/Restart chat host|Chat host is not/);
    const check = screen.getByRole("button", { name: "Check again" });
    fireEvent.click(check);
    await flush();
    expect(restartHost).toHaveBeenCalledTimes(1);
    // Nothing comes back while T3 Code is still down: the tab keeps saying so, never Starting.
    expect(screen.getByTestId("agent-chat-state")).toHaveAttribute("data-state", "host-unreachable");
    expect(screen.queryByRole("button", { name: /Restart/ })).toBeNull();
    expectNoInstallSurface();
  });

  it("overhaul-946: when T3 Code does not answer, the composer says so and offers Check again, never Restart chat host", async () => {
    const { restartHost } = attachedDesktop(UNREACHABLE);
    openComposer();
    await flush();
    const note = await screen.findByTestId("t3-code-note");
    expect(note).toHaveTextContent(NOT_RUNNING);
    expect(document.body.textContent).not.toMatch(/Chat host is not running|Restart chat host/);
    fireEvent.click(within(note).getByRole("button", { name: "Check again" }));
    await flush();
    expect(restartHost).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("t3-code-note")).toHaveTextContent(NOT_RUNNING);
    expectNoInstallSurface();
  });

  it("overhaul-946: a refused sign-in points the composer at Settings, with no check or restart", async () => {
    attachedDesktop(status("failed", "signInExpired"));
    openComposer();
    await flush();
    const note = await screen.findByTestId("t3-code-note");
    expect(note).toHaveTextContent(
      "T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link in Settings > Conversations.",
    );
    expect(within(note).getByRole("button", { name: "Open Settings" })).toBeVisible();
    expect(within(note).queryByRole("button", { name: /Check again|Restart|Retry/ })).toBeNull();
  });

  it("overhaul-946: with no T3 Code server saved, the composer says Ticketry is not connected and opens Settings", async () => {
    attachedDesktop(status("off"));
    openComposer();
    await flush();
    const note = await screen.findByTestId("t3-code-note");
    expect(note).toHaveTextContent(
      "Ticketry is not connected to T3 Code. Paste a pairing link in Settings > Conversations.",
    );
    expect(within(note).getByRole("button", { name: "Open Settings" })).toBeVisible();
    expect(document.body.textContent).not.toMatch(/Chat host is not running|Restart chat host/);
    expectNoInstallSurface();
  });
});
