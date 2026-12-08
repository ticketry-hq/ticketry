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
import { RunSplitButton } from "../features/agents/run-host/RunSplitButton";
import { useRunHostOverride } from "../features/agents/run-host/useRunHostOverride";
import { ConversationComposer } from "../features/conversations/composer/ConversationComposer";
import {
  IDLE_CHAT_LAUNCH,
  useConversationComposerStore,
} from "../features/conversations/composer/conversationComposerStore";
import { seedModuleLinks } from "../features/module-links";
import { useStudioStore } from "../features/projects/store";
import { DefaultHostControl } from "../features/settings/instant/DefaultHostControl";
import { initializeStudioRuntime, studioRuntime, type ChatHostStatus } from "../runtime";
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

function installGraphQl() {
  const reads = terminalSessionReadExecutor({
    readTaskTerminalSessions: async () => [],
    readScratchTerminalSessions: async () => [],
    readTaskResumableTerminalSessions: async () => [],
    readScratchResumableTerminalSessions: async () => [],
  });
  installDesktopGraphQlRuntime(async (document, variables) => {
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
  const views = {
    select: vi.fn(async () => {}),
    place: vi.fn(async () => {}),
    deselect: vi.fn(async () => {}),
    setOverlay: vi.fn(async () => {}),
    focus: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    subscribeState: vi.fn(async () => () => {}),
  };
  initializeStudioRuntime({
    ...studioRuntime(),
    agentChat: {
      ...agentChat,
      endpoint: async () => ({ origin: FAKE_ORIGIN, environmentId: "env-1", threads: {} }),
      views: views as never,
    },
  });
  return fakes;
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

function RunItem() {
  const override = useRunHostOverride();
  return (
    <RunSplitButton
      name="Run item"
      pendingLabel="Starting…"
      pending={false}
      onRun={() => {}}
      onChoose={() => {}}
      override={override}
    >
      Run
    </RunSplitButton>
  );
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
    resetChatViewStateForTests();
    resetChatOverlayForTests();
    resetChatEndpointForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.restoreAllMocks();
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

  it("overhaul-946: with T3 Code Ready and nothing installed, the run-host menu offers Run in chat", async () => {
    tauri.desktop = true;
    attachedDesktop(READY);
    render(
      <StudioApolloProvider>
        <RunItem />
      </StudioApolloProvider>,
    );
    await flush();
    const caret = await screen.findByRole("button", { name: "Choose where to run" });
    fireEvent.click(caret);
    const chat = await screen.findByRole("menuitem", { name: /^Run in chat/ });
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
