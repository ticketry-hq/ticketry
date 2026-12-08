import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useModalStore } from "../app/modal/modalStore";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { resetChatHostInstallForTests } from "../features/agent-chat/chatHostInstall";
import { resetChatHostStatusForTests } from "../features/agent-chat/chatHostStatus";
import { resetChatServerForTests } from "../features/agent-chat/server-mode/chatServerStore";
import {
  addChatServerRuntime,
  connectionFor,
  fakeChatServer,
  HOST_READY,
  hostFailed,
  PLACEHOLDER_LINK,
  serverState,
  type FakeChatServer,
} from "../features/agent-chat/server-mode/chatServerTestHarness";
import { SettingsModal } from "../features/studio/modals/SettingsModal";
import type { ChatHostStatus } from "../runtime";
import type { ChatHostInstallStatus } from "../runtime/chatHostInstallPayload";
import { StudioApolloProvider } from "../shared/apollo/StudioApolloProvider";
import {
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
} from "./chatHostInstallFixture";
import { installDesktopGraphQlRuntime } from "./desktopGraphQlRuntime";

// Acceptance for Settings > Conversations "Chat server" (Phase 6 S7): the real
// Settings dialog; the desktop's chat-server commands, install status and
// host status are faked at the runtime boundary. No server is dialled: the
// link is a placeholder on the stand-in port range.

function installGraphQl() {
  installDesktopGraphQlRuntime(async (document) => {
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
    return {} as never;
  });
}

async function flush() {
  await act(async () => {
    for (let tick = 0; tick < 8; tick += 1) await Promise.resolve();
  });
}

async function openConversationsSettings(
  server: FakeChatServer,
  install: ChatHostInstallStatus = installStatus("installed"),
  host: ChatHostStatus = HOST_READY,
) {
  const fakes = installChatHostRuntime(fakeInstallRuntime(install), host);
  addChatServerRuntime(server);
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

const block = () => screen.getByTestId("chat-server-block");
const status = () => screen.getByTestId("chat-server-status");
const field = () => within(block()).getByRole("textbox", { name: "Pairing link" });

async function connectWith(link: string) {
  fireEvent.change(field(), { target: { value: link } });
  fireEvent.click(within(block()).getByRole("button", { name: "Connect" }));
  await flush();
}

describe("overhaul acceptance — chat server", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    useModalStore.setState({ modalStack: [{ type: "settings" }], presentedNoticeIds: new Set() });
    installGraphQl();
    resetChatServerForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
  });

  afterEach(() => {
    cleanup();
    resetChatServerForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
    vi.restoreAllMocks();
  });

  it("[overhaul-939] connects to the person's T3 Code with a pasted link, ready at the next start", async () => {
    const server = fakeChatServer(serverState());
    await openConversationsSettings(server);
    expect(screen.getByTestId("chat-host-install-panel")).toBeInTheDocument();
    fireEvent.click(within(block()).getByRole("radio", { name: "My T3 Code" }));
    await flush();
    expect(server.runtime.setMode).toHaveBeenCalledWith("attached");
    await connectWith(PLACEHOLDER_LINK);
    expect(server.runtime.connect).toHaveBeenCalledWith(PLACEHOLDER_LINK);
    expect(within(status()).getByRole("status"))
      .toHaveTextContent("Connected to T3 Code 0.1.14. Restart Ticketry to start using it.");
    expect(within(block()).queryByRole("textbox", { name: "Pairing link" })).toBeNull();
    expect(within(block()).getByRole("button", { name: "Disconnect" })).toBeVisible();
    // This launch still runs the built-in server, so its install panel stays.
    expect(screen.getByTestId("chat-host-install-panel")).toBeInTheDocument();
  });

  it("[overhaul-941] asks for a new pairing link when the sign-in is refused, and restores Connected without a restart", async () => {
    const server = fakeChatServer(serverState({
      savedMode: "attached",
      launchMode: "attached",
      connection: connectionFor(),
      hostStatus: hostFailed("signInExpired"),
    }));
    const { restartHost, reportHost } = await openConversationsSettings(
      server,
      installStatus("notInstalled"),
      hostFailed("signInExpired"),
    );
    expect(within(status()).getByRole("alert"))
      .toHaveTextContent("T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link.");
    expect(field()).toBeVisible();
    // An attached launch needs no install: the install panel and its Download are not shown.
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
    expect(screen.queryByRole("button", { name: /Download/ })).toBeNull();
    // Connect saves the new sign-in at once; the host's next check accepts it and says Ready.
    const attached = { savedMode: "attached", launchMode: "attached", connection: connectionFor() } as const;
    server.next.connect = serverState({ ...attached, hostStatus: hostFailed("signInExpired") });
    await connectWith(PLACEHOLDER_LINK);
    expect(server.runtime.connect).toHaveBeenCalledWith(PLACEHOLDER_LINK);
    server.set(serverState({ ...attached, hostStatus: HOST_READY }));
    act(() => reportHost(HOST_READY));
    await flush();
    expect(within(status()).getByRole("status")).toHaveTextContent("Chats run on your T3 Code server (T3 Code 0.1.14).");
    expect(within(block()).queryByRole("textbox", { name: "Pairing link" })).toBeNull();
    expect(restartHost).not.toHaveBeenCalled();
  });

  it("overhaul-943 (page half; Rust holds the marker) refuses a switch while chats are live, beside the choice, which keeps the keyboard", async () => {
    const server = fakeChatServer(serverState({
      savedMode: "attached", launchMode: "attached", connection: connectionFor(),
    }));
    server.next.setMode = {
      refused: "workBlocks",
      message: "Chat runs on this chat server are still live or being cleaned up. End them, then try again.",
      blocking: { liveRuns: 2, pendingCleanups: 0 },
    };
    await openConversationsSettings(server);
    const builtIn = within(block()).getByRole("radio", { name: "Built into Ticketry" });
    fireEvent.click(builtIn);
    await flush();
    expect(server.runtime.setMode).toHaveBeenCalledWith("builtIn");
    const notice = screen.getByTestId("chat-server-choice-notice");
    expect(within(notice).getByRole("alert")).toHaveTextContent("End your 2 live chats first.");
    expect(within(notice).getByTestId("agent-chat-icon-error")).toBeInTheDocument();
    const group = within(block()).getByRole("radiogroup", { name: "Chat server" });
    expect(group.getAttribute("aria-describedby")).toContain(notice.id);
    expect(within(group).getByRole("radio", { name: "My T3 Code" })).toHaveAttribute("aria-checked", "true");
    expect(builtIn).toBeEnabled();
    expect(builtIn).toHaveFocus();
    expect(server.state.savedMode).toBe("attached");
  });

  it("[overhaul-945] refuses a T3 Code that speaks another protocol, and warns when another version connects", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached" }));
    server.next.connect = {
      refused: "protocolDiffers",
      message: "This T3 Code version cannot run Ticketry chats yet (protocol 4, needs 3).",
    };
    await openConversationsSettings(server);
    await connectWith(PLACEHOLDER_LINK);
    expect(within(screen.getByTestId("chat-server-connect-notice")).getByRole("alert"))
      .toHaveTextContent("This T3 Code version cannot run Ticketry chats yet (protocol 4, needs 3).");
    server.next.connect = serverState({ savedMode: "attached", connection: connectionFor("0.1.15") });
    await connectWith(PLACEHOLDER_LINK);
    expect(status()).toHaveTextContent("Connected to T3 Code 0.1.15. Restart Ticketry to start using it.");
    expect(screen.getByTestId("chat-server-warning")).toHaveTextContent("Ticketry was tested with T3 Code 0.1.14.");
  });
});
