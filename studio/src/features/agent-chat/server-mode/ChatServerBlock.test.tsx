import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatServerAnswer } from "../../../runtime/chatServerPayload";
import { StudioApolloProvider } from "../../../shared/apollo/StudioApolloProvider";
import {
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
} from "../../../test/chatHostInstallFixture";
import { resetChatHostInstallForTests } from "../chatHostInstall";
import { resetChatHostStatusForTests } from "../chatHostStatus";
import { ChatServerBlock } from "./ChatServerBlock";
import { chatServerStore, resetChatServerForTests } from "./chatServerStore";
import {
  addChatServerRuntime,
  connectionFor,
  fakeChatServer,
  HOST_READY,
  HOST_UNREACHABLE,
  hostFailed,
  NOT_A_LINK,
  PLACEHOLDER_LINK,
  serverState,
  type FakeChatServer,
} from "./chatServerTestHarness";

async function flush() {
  await act(async () => {
    for (let tick = 0; tick < 8; tick += 1) await Promise.resolve();
  });
}

function mount(server: FakeChatServer | null, host = HOST_READY) {
  const fakes = installChatHostRuntime(fakeInstallRuntime(installStatus("installed")), host);
  if (server) addChatServerRuntime(server);
  render(
    <StudioApolloProvider>
      <ChatServerBlock />
    </StudioApolloProvider>,
  );
  return fakes;
}

const block = () => screen.getByTestId("chat-server-block");
const status = () => screen.getByTestId("chat-server-status");
const radio = (name: string) => screen.getByRole("radio", { name });
const field = () => screen.getByRole("textbox", { name: "Pairing link" });
const connectNotice = () => screen.getByTestId("chat-server-connect-notice");

function paste(link: string) {
  fireEvent.change(field(), { target: { value: link } });
}

describe("Chat server block", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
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

  it("says the choice needs the desktop app where there are no chat-server commands", async () => {
    mount(null);
    expect(within(block()).getByText("Choosing a chat server needs the desktop app.")).toBeVisible();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("shows nothing in a build without chat", async () => {
    const server = fakeChatServer(serverState());
    server.runtime.read = vi.fn(async () => ({ refused: "unsupported" as const }));
    mount(server);
    await flush();
    expect(screen.queryByTestId("chat-server-block")).toBeNull();
  });

  it("disables the choice while reading and says so after a second", async () => {
    const server = fakeChatServer(serverState());
    server.runtime.read = vi.fn(() => new Promise<ChatServerAnswer>(() => {}));
    mount(server);
    expect(radio("Built into Ticketry")).toBeDisabled();
    expect(status()).toHaveTextContent("");
    expect(await within(status()).findByText("Checking the chat server…", {}, { timeout: 2000 })).toBeVisible();
  });

  it("offers Retry after a read it cannot use", async () => {
    const server = fakeChatServer(serverState());
    const read = server.runtime.read;
    server.runtime.read = vi.fn(async () => ({
      refused: "storage" as const, message: "Ticketry could not read its chat runs.",
    }));
    mount(server);
    await flush();
    expect(within(status()).getByRole("alert")).toHaveTextContent("Ticketry could not read its chat runs.");
    expect(radio("Built into Ticketry")).toBeDisabled();
    server.runtime.read = read;
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await flush();
    expect(radio("Built into Ticketry")).toBeEnabled();
  });

  it("locks the choice that an environment setting decides", async () => {
    mount(fakeChatServer(serverState({ overriddenBy: "TICKETRY_T3_EXECUTABLE" })));
    await flush();
    expect(radio("Built into Ticketry")).toBeDisabled();
    expect(radio("My T3 Code")).toBeDisabled();
    expect(screen.getByTestId("chat-server-override")).toHaveTextContent("Set by TICKETRY_T3_EXECUTABLE");
  });

  it("names the development endpoint file when it decides", async () => {
    mount(fakeChatServer(serverState({ overriddenBy: "TICKETRY_AGENT_CHAT_DEV" })));
    await flush();
    expect(screen.getByTestId("chat-server-override")).toHaveTextContent("Set by the development endpoint file");
  });

  it("saves My T3 Code at once and shows the steps and the Pairing link field", async () => {
    const server = fakeChatServer(serverState());
    mount(server);
    await flush();
    fireEvent.click(radio("My T3 Code"));
    await flush();
    expect(server.runtime.setMode).toHaveBeenCalledWith("attached");
    expect(radio("My T3 Code")).toHaveAttribute("aria-checked", "true");
    const steps = within(screen.getByTestId("chat-server-connect-form")).getAllByRole("listitem");
    expect(steps.map((step) => step.textContent)).toEqual([
      "Open T3 Code.",
      "Under Settings > Sharing & access > Authorized clients, choose Create link, name it Ticketry, and leave the permissions on.",
      "Paste the link here within 5 minutes.",
    ]);
    expect(field()).toHaveAttribute("autocomplete", "off");
    expect(field()).toHaveAttribute("type", "text");
    expect(screen.getByRole("button", { name: "Connect" })).toBeDisabled();
    paste(PLACEHOLDER_LINK);
    expect(screen.getByRole("button", { name: "Connect" })).toBeEnabled();
  });

  it("shows Connecting while the link is checked, then clears the field and keeps no link", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached" }));
    let answer: (value: ReturnType<typeof serverState>) => void = () => {};
    server.runtime.connect = vi.fn(() => new Promise<ChatServerAnswer>((resolve) => {
      answer = resolve;
    }));
    mount(server);
    await flush();
    paste(PLACEHOLDER_LINK);
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    await flush();
    const button = screen.getByRole("button", { name: "Connecting…" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(within(connectNotice()).getByRole("status")).toHaveTextContent("Connecting to T3 Code…");
    fireEvent.click(button);
    expect(server.runtime.connect).toHaveBeenCalledTimes(1);
    expect(server.runtime.connect).toHaveBeenCalledWith(PLACEHOLDER_LINK);
    const connected = serverState({ savedMode: "attached", connection: connectionFor() });
    server.set(connected);
    await act(async () => answer(connected));
    await flush();
    expect(within(status()).getByRole("status"))
      .toHaveTextContent("Connected to T3 Code 0.1.14. Restart Ticketry to start using it.");
    expect(screen.queryByRole("textbox", { name: "Pairing link" })).toBeNull();
    expect(status()).toHaveFocus();
    expect(JSON.stringify(chatServerStore.getState())).not.toContain("TEST-PLACEHOLDER");
  });

  it("keeps a paste that is not a pairing link and returns focus to the field", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached" }));
    server.next.connect = { refused: "notAPairingLink", message: "That is not a T3 Code pairing link." };
    mount(server);
    await flush();
    paste(NOT_A_LINK);
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    await flush();
    expect(within(connectNotice()).getByRole("alert"))
      .toHaveTextContent("That is not a T3 Code pairing link. It looks like http://…/pair#token=….");
    expect(within(connectNotice()).getByTestId("agent-chat-icon-error")).toBeInTheDocument();
    expect(field()).toHaveValue(NOT_A_LINK);
    expect(field()).toHaveFocus();
    expect(field()).toHaveAttribute("aria-invalid", "true");
  });

  it("clears a spent link and asks for another", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached" }));
    server.next.connect = { refused: "linkExpiredOrUsed", message: "That link has expired or was already used." };
    mount(server);
    await flush();
    paste(PLACEHOLDER_LINK);
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    await flush();
    expect(connectNotice()).toHaveTextContent("That link has expired or was already used. Create a new one in T3 Code.");
    expect(field()).toHaveValue("");
    expect(field()).toHaveFocus();
  });

  it("keeps the link when nothing answered, so Connect can be tried again", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached" }));
    server.next.connect = { refused: "notAnswering", message: "T3 Code is not answering on this Mac." };
    mount(server);
    await flush();
    paste(PLACEHOLDER_LINK);
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    await flush();
    expect(connectNotice()).toHaveTextContent("T3 Code is not answering on this Mac. Open T3 Code, then try again.");
    expect(screen.getByRole("button", { name: "Connect" })).toBeEnabled();
    expect(field()).toHaveValue(PLACEHOLDER_LINK);
  });

  it("asks for a restart after choosing built-in in an attached launch", async () => {
    mount(fakeChatServer(serverState({ launchMode: "attached", connection: connectionFor() })));
    await flush();
    expect(status()).toHaveTextContent("Restart Ticketry to go back to the built-in server.");
    expect(screen.queryByRole("button", { name: /Restart/ })).toBeNull();
  });

  it("warns when T3 Code is not running and checks again without restarting", async () => {
    const attached = serverState({
      savedMode: "attached", launchMode: "attached", connection: connectionFor(), hostStatus: HOST_UNREACHABLE,
    });
    const server = fakeChatServer(attached);
    const { restartHost } = mount(server, HOST_UNREACHABLE);
    await flush();
    expect(status()).toHaveTextContent("T3 Code is not running. Open T3 Code; Ticketry reconnects by itself.");
    expect(within(status()).getByTestId("agent-chat-icon-warning")).toBeInTheDocument();
    server.set({ ...attached, hostStatus: HOST_READY });
    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    await flush();
    expect(restartHost).toHaveBeenCalledTimes(1);
    expect(status()).toHaveTextContent("Chats run on your T3 Code server (T3 Code 0.1.14).");
  });

  it("reads again when the host's status changes", async () => {
    const attached = serverState({
      savedMode: "attached", launchMode: "attached", connection: connectionFor(), hostStatus: HOST_UNREACHABLE,
    });
    const server = fakeChatServer(attached);
    const { reportHost } = mount(server, HOST_UNREACHABLE);
    await flush();
    server.set({ ...attached, hostStatus: HOST_READY });
    act(() => reportHost(HOST_READY));
    await flush();
    expect(status()).toHaveTextContent("Chats run on your T3 Code server (T3 Code 0.1.14).");
  });

  it("offers Check again and the form when a different server answers", async () => {
    mount(fakeChatServer(serverState({
      savedMode: "attached", launchMode: "attached", connection: connectionFor(), hostStatus: hostFailed("serverChanged"),
    })));
    await flush();
    expect(within(status()).getByRole("alert")).toHaveTextContent(
      "A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link.",
    );
    expect(screen.getByRole("button", { name: "Check again" })).toBeVisible();
    expect(field()).toBeVisible();
  });

  it("warns about another version and a sign-in ending within seven days", async () => {
    mount(fakeChatServer(serverState({
      savedMode: "attached", launchMode: "attached", connection: connectionFor("0.1.15", 3),
    })));
    await flush();
    const warnings = screen.getAllByTestId("chat-server-warning").map((warning) => warning.textContent);
    expect(warnings[0]).toBe("Ticketry was tested with T3 Code 0.1.14.");
    expect(warnings[1]).toMatch(/^Ticketry's sign-in ends on .+\. Paste a new pairing link before then\.$/);
    expect(field()).toBeVisible();
  });

  it("asks before Disconnect, with focus on Keep; Escape keeps and returns focus", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached", connection: connectionFor() }));
    mount(server);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Disconnect" }));
    expect(screen.getByRole("button", { name: "Keep" })).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("button", { name: "Keep" }), { key: "Escape" });
    expect(screen.queryByRole("button", { name: "Keep" })).toBeNull();
    expect(screen.getByRole("button", { name: "Disconnect" })).toHaveFocus();
    expect(server.runtime.disconnect).not.toHaveBeenCalled();
  });

  it("says what is left to do in T3 Code after Disconnect", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached", connection: connectionFor() }));
    server.next.disconnect = {
      server: serverState({ savedMode: "attached" }),
      removedRunServers: false,
    };
    mount(server);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Disconnect" }));
    fireEvent.click(within(block()).getAllByRole("button", { name: "Disconnect" })[0]!);
    await flush();
    const after = screen.getByTestId("chat-server-after-disconnect");
    expect(after).toHaveTextContent(
      "Disconnected. T3 Code was not running, so nothing was tidied there. In T3 Code remove 'Ticketry' and any 'ticketry-chat-…' under Authorized clients.",
    );
    expect(after).toHaveFocus();
    expect(field()).toBeVisible();
  });

  it("says Disconnect waits for ended chats being tidied, beside the button", async () => {
    const server = fakeChatServer(serverState({ savedMode: "attached", connection: connectionFor() }));
    server.next.disconnect = {
      refused: "workBlocks", message: "Rust sentence.", blocking: { liveRuns: 0, pendingCleanups: 2 },
    };
    mount(server);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Disconnect" }));
    fireEvent.click(within(block()).getAllByRole("button", { name: "Disconnect" })[0]!);
    await flush();
    expect(screen.getByTestId("chat-server-disconnect-notice")).toHaveTextContent(
      "Ticketry is still tidying up 2 ended chats on this server. Try again in a minute.",
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "Disconnect" })).toHaveFocus());
  });
});
