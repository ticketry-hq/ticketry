import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { resetChatHostInstallForTests } from "../features/agent-chat/chatHostInstall";
import { resetChatHostStatusForTests } from "../features/agent-chat/chatHostStatus";
import { ConversationComposer } from "../features/conversations/composer/ConversationComposer";
import {
  IDLE_CHAT_LAUNCH,
  useConversationComposerStore,
} from "../features/conversations/composer/conversationComposerStore";
import { seedModuleLinks } from "../features/module-links";
import { useStudioStore } from "../features/projects/store";
import { startInstantChangeFlow } from "../features/studio/modals/PlanFeature";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import { useClientStore } from "../state/clientStore";
import {
  failedStatus,
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
  type FakeInstall,
} from "./chatHostInstallFixture";
import { installDesktopGraphQlRuntime, terminalSessionReadExecutor } from "./desktopGraphQlRuntime";

// Acceptance for the pinned chat host's first-use install (Phase 5) as the
// page sees it: the real Settings dialog, composer and Instant entry; the
// desktop's install commands, their events and the host status are faked at
// the runtime boundary. Nothing is downloaded and no t3 runs here.

const STARTING = { state: "starting", reason: null, found: null, expected: null } as const;
const READY = { state: "ready", reason: null, found: null, expected: null } as const;
const UNKNOWN = { state: "unknown", reason: null, found: null, expected: null } as const;

let terminalCreates: Array<Record<string, unknown>> = [];

function installGraphQl() {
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

async function openConversationsSettings(install: FakeInstall, host: Parameters<typeof installChatHostRuntime>[1] = UNKNOWN) {
  const fakes = installChatHostRuntime(install, host);
  render(
    <StudioApolloProvider>
      <SettingsModal />
    </StudioApolloProvider>,
  );
  fireEvent.click(screen.getByRole("tab", { name: "Conversations" }));
  await screen.findByRole("textbox", { name: "Conversation starter prompt" });
  await flush();
  return fakes;
}

const panel = () => screen.getByTestId("chat-host-install-panel");

describe("overhaul acceptance — chat host install", () => {
  beforeEach(() => {
    terminalCreates = [];
    vi.spyOn(console, "warn").mockImplementation(() => {});
    useModalStore.setState({ modalStack: [{ type: "settings" }], presentedNoticeIds: new Set() });
    installGraphQl();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
  });

  afterEach(() => {
    cleanup();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.restoreAllMocks();
  });

  it("[overhaul-931] downloads the chat host from Settings with progress, then shows it Ready", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    const { reportHost } = await openConversationsSettings(install);
    expect(within(panel()).getByText("Chat runs in T3 Code 0.1.14, a one-time 150 MB download from GitHub.")).toBeVisible();
    expect(install.calls).toEqual([]);

    fireEvent.click(within(panel()).getByRole("button", { name: "Download chat host (150 MB)" }));
    await flush();
    expect(install.calls).toEqual(["install"]);
    act(() => install.emit(installStatus("downloading")));
    const bar = within(panel()).getByRole("progressbar", { name: "Chat host install progress" });
    expect(bar).toHaveAttribute("aria-valuenow", "39");
    expect(bar).toHaveAttribute("aria-valuetext", "58.1 of 150.2 MB");
    act(() => install.emit(installStatus("verifying")));
    expect(within(panel()).getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
    act(() => install.emit(installStatus("unpacking")));
    expect(within(panel()).getByTestId("chat-host-install-status")).toHaveTextContent("Installing — 1,204 of 3,169 files");
    const files = within(panel()).getByRole("progressbar", { name: "Chat host install progress" });
    expect(files).toHaveAttribute("aria-valuenow", "38");
    expect(files).toHaveAttribute("aria-valuetext", "1,204 of 3,169 files");
    act(() => install.emit(installStatus("installed")));
    act(() => reportHost(STARTING));
    act(() => reportHost(READY));
    expect(within(panel()).getByText("Chat host installed (T3 Code 0.1.14).")).toBeVisible();
    expect(within(panel()).getByTestId("chat-host-line")).toHaveTextContent("Chat host ready");
    expect(within(panel()).queryByRole("progressbar")).toBeNull();
  });

  it("[overhaul-932] cancels and resumes a download with the keyboard staying on the one button", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await openConversationsSettings(install);
    const button = within(panel()).getByRole("button", { name: "Download chat host (150 MB)" });
    button.focus();
    fireEvent.click(button);
    await flush();
    act(() => install.emit(installStatus("downloading")));
    expect(button).toHaveAccessibleName("Cancel");
    expect(button).toHaveFocus();

    fireEvent.click(button);
    await flush();
    act(() => install.emit(installStatus("notInstalled", { partialBytes: 58_100_000 })));
    expect(button).toHaveAccessibleName("Resume download");
    expect(button).toHaveFocus();
    expect(within(panel()).getByText("Download paused: 58.1 of 150.2 MB.")).toBeVisible();

    fireEvent.click(button);
    await flush();
    act(() => install.emit(installStatus("downloading", { received: 60_000_000 })));
    expect(button).toHaveAccessibleName("Cancel");
    expect(button).toHaveFocus();
    expect(install.calls).toEqual(["install", "cancel", "install"]);
  });

  it("[overhaul-933] reports a checksum failure that ran nothing, and Retry downloads again", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await openConversationsSettings(install);
    within(panel()).getByRole("button", { name: "Cancel" }).focus();
    act(() => install.emit(installStatus("verifying")));
    act(() => install.emit(failedStatus("checksumMismatch")));
    const alert = within(panel()).getByRole("alert");
    expect(alert).toHaveTextContent(
      "The download was not the expected T3 Code 0.1.14, so Ticketry deleted it. Nothing from it was run.",
    );
    expect(alert.textContent).not.toMatch(/checksumMismatch|TICKETRY_T3_EXECUTABLE/);
    const retry = within(panel()).getByRole("button", { name: "Retry" });
    expect(retry).toHaveFocus();
    fireEvent.click(retry);
    await flush();
    expect(install.calls).toEqual(["install"]);
    act(() => install.emit(installStatus("downloading", { received: 1_000_000 })));
    // The alert region stays mounted (so a later failure is read) and is empty.
    expect(within(panel()).getByRole("alert")).toHaveTextContent("");
    // Retry swaps in place to Cancel, so the keyboard stays on it.
    expect(within(panel()).getByRole("button", { name: "Cancel" })).toHaveFocus();
  });

  it("[overhaul-934] hides Chat everywhere on a Mac older than macOS 14, including the no-prompt Instant entry", async () => {
    const install = fakeInstallRuntime(installStatus("unsupported"));
    await openConversationsSettings(install);
    expect(screen.queryByRole("radiogroup", { name: "New agents start in" })).toBeNull();
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
    cleanup();

    seedModuleLinks([{ id: "link-1", moduleId: "module-1", path: "/repos/ticketry" }]);
    useStudioStore.setState({ selectedProjectId: "project-1" });
    useClientStore.setState({ selectedModuleId: "module-1", collapsedStateIds: new Set() });
    useConversationComposerStore.setState({ open: true, draft: "", presetHost: null, chatLaunch: IDLE_CHAT_LAUNCH });
    render(
      <StudioApolloProvider>
        <ConversationComposer />
      </StudioApolloProvider>,
    );
    await flush();
    await waitFor(() => expect(screen.getByRole("button", { name: "Start" })).toBeVisible());
    expect(screen.queryByRole("radiogroup", { name: "Where the conversation runs" })).toBeNull();
    cleanup();

    // The saved Default is Chat, yet the no-prompt entry starts a terminal at once.
    useConversationComposerStore.setState({ open: false, presetHost: null });
    startInstantChangeFlow();
    await waitFor(() => expect(terminalCreates).toHaveLength(1));
    expect(useConversationComposerStore.getState().open).toBe(false);
    expect(install.calls).toEqual([]);
  });

  it("[overhaul-935] reinstalls a damaged chat host, and the host comes back Ready with no manual Retry", async () => {
    const install = fakeInstallRuntime(installStatus("damaged"));
    const { reportHost, restartHost } = await openConversationsSettings(install, {
      state: "failed", reason: "executableChanged", found: null, expected: null,
    });
    expect(within(panel()).getByRole("alert")).toHaveTextContent(
      "The installed chat host changed after it was checked, so Ticketry will not run it.",
    );
    expect(within(panel()).queryByTestId("chat-host-line")).toBeNull();
    fireEvent.click(within(panel()).getByRole("button", { name: "Reinstall (150 MB)" }));
    await flush();
    expect(install.calls).toEqual(["reinstall"]);
    const afterFailure = () => {
      expect(within(panel()).getByTestId("chat-host-install-status")).not.toHaveTextContent("changed after it was checked");
      expect(within(within(panel()).getByTestId("chat-host-install-status")).getByRole("alert")).toHaveTextContent("");
      expect(within(panel()).queryByRole("button", { name: /Reinstall/ })).toBeNull();
    };
    act(() => install.emit(installStatus("downloading")));
    afterFailure();
    expect(within(panel()).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "39");
    act(() => install.emit(installStatus("verifying")));
    afterFailure();
    expect(within(panel()).getByText("Checking the download…")).toBeVisible();
    act(() => install.emit(installStatus("unpacking")));
    afterFailure();
    expect(within(panel()).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "38");
    act(() => install.emit(installStatus("installed")));
    afterFailure();
    expect(within(panel()).queryByRole("progressbar")).toBeNull();
    act(() => reportHost(STARTING));
    act(() => reportHost(READY));
    expect(within(panel()).getByTestId("chat-host-line")).toHaveTextContent("Chat host ready");
    expect(restartHost).not.toHaveBeenCalled();
    expect(within(panel()).queryByRole("button", { name: /Retry|Restart/ })).toBeNull();
  });
});
