import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import { StudioApolloProvider } from "../../../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../../../state/clientStore";
import {
  everyInstallStatus,
  failedStatus,
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
  type FakeInstall,
} from "../../../test/chatHostInstallFixture";
import {
  installDesktopGraphQlRuntime,
  terminalSessionReadExecutor,
} from "../../../test/desktopGraphQlRuntime";
import { resetChatHostInstallForTests } from "../../agent-chat/chatHostInstall";
import { resetChatHostStatusForTests, startChatHostStatus } from "../../agent-chat/chatHostStatus";
import { useModalStore } from "../../../shared/modal/modalStore";
import { seedModuleLinks } from "../../module-links";
import { useStudioStore } from "../../projects/store";
import { startInstantChangeFlow } from "../../studio/modals/PlanFeature";
import { ConversationComposer } from "./ConversationComposer";
import { IDLE_CHAT_LAUNCH, useConversationComposerStore } from "./conversationComposerStore";

const launches = vi.hoisted(() => [] as Array<{ hostReady: boolean }>);

vi.mock("../../agents/terminal/chatConversationLaunch", async (importOriginal) => {
  const original = await importOriginal<typeof import("../../agents/terminal/chatConversationLaunch")>();
  return {
    ...original,
    launchChatConversation: vi.fn((input: never, hostReady: boolean) => {
      launches.push({ hostReady });
      return original.launchChatConversation(input, hostReady);
    }),
  };
});

let terminalCreates: Array<Record<string, unknown>> = [];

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
      return {
        instant_launch_setting: {
          __typename: "KeybindingSetting",
          scope: "host",
          key: "instant_launch",
          value: { initial_prompt: "", auto_close: false, default_host: "t3_thread" },
          updated_at: "2026-12-08T10:00:00Z",
        },
      } as never;
    }
    if (operation === "CreateTerminalSession") {
      terminalCreates.push(variables as Record<string, unknown>);
      const id = `instant-run-${terminalCreates.length}`;
      return {
        terminal_session: {
          __typename: "AgentTerminalSessions",
          agent_run_id: id,
          module_id: "module-1",
          scope: "instant",
          doc_rel_path: null,
          created_at: "2026-12-08T10:00:00Z",
          agent_run: { __typename: "AgentRuns", id, agent: "claude", launch_state: null, launch_model: null },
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

async function renderWith(install: FakeInstall) {
  installChatHostRuntime(install);
  startChatHostStatus();
  render(
    <StudioApolloProvider>
      <ConversationComposer />
    </StudioApolloProvider>,
  );
  await screen.findByRole("radio", { name: "Default (Chat)" });
  await flush();
}

describe("ConversationComposer, chat host install (Phase 5)", () => {
  beforeEach(() => {
    launches.length = 0;
    terminalCreates = [];
    vi.spyOn(console, "warn").mockImplementation(() => {});
    installRuntime();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    seedModuleLinks([{ id: "link-1", moduleId: "module-1", path: "/repos/ticketry" }]);
    useStudioStore.setState({ selectedProjectId: "project-1" });
    useClientStore.setState({ selectedModuleId: "module-1", collapsedStateIds: new Set() });
    useConversationComposerStore.setState({ open: true, draft: "", presetHost: null, chatLaunch: IDLE_CHAT_LAUNCH });
    useModalStore.setState({ modalStack: [] });
  });

  afterEach(() => {
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.restoreAllMocks();
  });

  it("gives each blocking install state a note under the host choice", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await renderWith(install);
    for (const status of everyInstallStatus()) {
      if (status.state === "unsupported") continue;
      act(() => install.emit(status));
      const note = screen.queryByTestId("chat-host-install-note");
      if (status.state === "installed" || status.state === "external") {
        expect(note, status.state).toBeNull();
        continue;
      }
      expect(note?.textContent, status.state).toBeTruthy();
      expect(note?.textContent, status.state).not.toContain("TICKETRY_T3_EXECUTABLE");
      const radiogroup = screen.getByRole("radiogroup", { name: "Where the conversation runs" });
      expect(radiogroup.getAttribute("aria-describedby"), status.state).toBe(note?.id);
    }
  });

  it("not installed: the note offers the sized download, and Start refuses Chat with a terminal instead", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await renderWith(install);
    const note = screen.getByTestId("chat-host-install-note");
    expect(note).toHaveTextContent("Chat runs in T3 Code 0.1.14, a one-time 150 MB download from GitHub.");
    fireEvent.click(screen.getByRole("button", { name: "Download chat host (150 MB)" }));
    await flush();
    expect(install.calls).toEqual(["install"]);

    fireEvent.change(screen.getByRole("textbox", { name: "First message for the new conversation" }), {
      target: { value: "Explain the flicker" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(launches).toEqual([{ hostReady: false }]);
    fireEvent.click(await screen.findByRole("button", { name: "Start in a terminal instead" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
  });

  it("download failed: an alert with Retry and Open Settings", async () => {
    const install = fakeInstallRuntime(failedStatus("offline"));
    await renderWith(install);
    expect(screen.getByTestId("chat-host-install-note")).toHaveTextContent("Chat host download failed.");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await flush();
    expect(install.calls).toEqual(["install"]);
    fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
    expect(useModalStore.getState().modalStack.some((modal) => modal.type === "settings")).toBe(true);
  });

  it("downloading: a progress note, no button", async () => {
    await renderWith(fakeInstallRuntime(installStatus("downloading")));
    const note = screen.getByTestId("chat-host-install-note");
    expect(note).toHaveTextContent("Downloading chat host — 39%");
    expect(note).toHaveAttribute("role", "status");
    expect(screen.queryByTestId("chat-host-install-action")).toBeNull();
  });

  it("unsupported: no host choice, and a Chat default starts a terminal", async () => {
    installChatHostRuntime(fakeInstallRuntime(installStatus("unsupported")));
    startChatHostStatus();
    render(
      <StudioApolloProvider>
        <ConversationComposer />
      </StudioApolloProvider>,
    );
    await flush();
    await waitFor(() => expect(screen.getByRole("button", { name: "Start" })).toBeVisible());
    expect(screen.queryByRole("radiogroup", { name: "Where the conversation runs" })).toBeNull();
    fireEvent.change(screen.getByRole("textbox", { name: "First message for the new conversation" }), {
      target: { value: "Explain the flicker" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(launches).toHaveLength(0);
  });

  it("unsupported: the no-prompt entry with a Chat default launches a terminal at once", async () => {
    installChatHostRuntime(fakeInstallRuntime(installStatus("unsupported")));
    useConversationComposerStore.setState({ open: false, presetHost: null });
    startInstantChangeFlow();
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(useConversationComposerStore.getState().open).toBe(false);
  });
});
