import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import { CHAT_HOST_READY } from "../../../runtime/chatHostStatusPayload";
import { StudioApolloProvider } from "../../../shared/apollo/StudioApolloProvider";
import { installDesktopGraphQlRuntime } from "../../../test/desktopGraphQlRuntime";
import {
  chatHostStatusStore,
  resetChatHostStatusForTests,
  startChatHostStatus,
} from "../../agent-chat/chatHostStatus";
import { resetChatHostInstallForTests } from "../../agent-chat/chatHostInstall";
import {
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
} from "../../../test/chatHostInstallFixture";
import { CHAT_NEEDS_FINISH_NOTE, CHAT_NEEDS_INSTALL_NOTE, DEFAULT_HOST_SPINNER_DELAY_MS } from "./DefaultHostControl";
import { InstantSettingsPanel } from "./InstantSettingsPanel";

const gate = vi.hoisted(() => ({ chatOffered: true }));

vi.mock("../../agent-chat/chatTabGate", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../agent-chat/chatTabGate")>()),
  chatAvailable: () => gate.chatOffered,
}));

interface StoredSetting {
  initial_prompt: string;
  auto_close: boolean;
  default_host?: string;
}

let stored: StoredSetting;
let saves: Array<Record<string, unknown>>;
let operations: string[];
let readAnswer: "answer" | "fail" | "hold";
let saveAnswer: "answer" | "fail" | "hold";
let releaseSave: (() => void) | null;

function settingRow(value: StoredSetting) {
  return {
    __typename: "KeybindingSetting",
    scope: "host",
    key: "instant_launch",
    value,
    updated_at: "2026-12-08T10:00:00Z",
  };
}

function installRuntime() {
  installDesktopGraphQlRuntime(async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "LoadInstantLaunchSetting") {
      if (readAnswer === "fail") throw new Error("settings offline");
      if (readAnswer === "hold") return new Promise(() => {}) as never;
      return { instant_launch_setting: settingRow(stored) } as never;
    }
    if (operation === "UpdateInstantLaunchSetting" || operation === "UpdateInstantLaunchDefaultHost") {
      operations.push(operation);
      const input = variables as Record<string, unknown>;
      saves.push(input);
      if (saveAnswer === "fail") throw new Error("database is locked");
      if (saveAnswer === "hold") {
        await new Promise<void>((resolve) => {
          releaseSave = resolve;
        });
      }
      stored = {
        initial_prompt: input.initialPrompt as string,
        auto_close: input.autoClose as boolean,
        default_host: (input.defaultHost as string | undefined) ?? stored.default_host ?? "terminal",
      };
      return { update_instant_launch_setting: settingRow(stored) } as never;
    }
    return {} as never;
  });
}

function renderPanel() {
  return render(
    <StudioApolloProvider>
      <InstantSettingsPanel />
    </StudioApolloProvider>,
  );
}

function hostGroup() {
  return screen.getByRole("radiogroup", { name: "New agents start in" });
}

describe("Settings > Conversations default host", () => {
  beforeEach(() => {
    gate.chatOffered = true;
    stored = { initial_prompt: "Keep changes local.", auto_close: false };
    saves = [];
    operations = [];
    readAnswer = "answer";
    saveAnswer = "answer";
    releaseSave = null;
    installRuntime();
    resetChatHostStatusForTests();
    startChatHostStatus();
  });

  afterEach(() => {
    resetChatHostStatusForTests();
  });

  it("Loading: the control is shown disabled with Loading…", async () => {
    readAnswer = "hold";
    renderPanel();
    expect(await screen.findByText("Loading…")).toBeVisible();
    expect(hostGroup()).toHaveAttribute("aria-disabled", "true");
    for (const radio of screen.getAllByRole("radio")) expect(radio).toBeDisabled();
  });

  it("Saved: a row saved before the default host existed reads Terminal", async () => {
    renderPanel();
    await waitFor(() => expect(screen.getByRole("radio", { name: "Terminal" }))
      .toHaveAttribute("aria-checked", "true"));
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "false");
  });

  it("Saved: a stored Chat default reads Chat", async () => {
    stored.default_host = "t3_thread";
    renderPanel();
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" }))
      .toHaveAttribute("aria-checked", "true"));
  });

  it("Load failed: an error with Retry and no saveable control", async () => {
    readAnswer = "fail";
    renderPanel();
    expect(await screen.findByText("The default host could not be loaded.")).toBeVisible();
    expect(screen.queryByRole("radiogroup", { name: "New agents start in" })).toBeNull();
    readAnswer = "answer";
    fireEvent.click(
      screen.getAllByRole("button", { name: "Retry" }).at(-1)!,
    );
    await waitFor(() => expect(screen.getByRole("radio", { name: "Terminal" }))
      .toHaveAttribute("aria-checked", "true"));
    expect(saves).toHaveLength(0);
  });

  it("Saving: the choice shows at once and the spinner waits 300 ms", async () => {
    saveAnswer = "hold";
    renderPanel();
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" })).toBeEnabled());
    screen.getByRole("radio", { name: "Terminal" }).focus();
    fireEvent.keyDown(hostGroup(), { key: "ArrowRight" });
    const chat = screen.getByRole("radio", { name: "Chat" });
    expect(chat).toHaveAttribute("aria-checked", "true");
    expect(hostGroup()).toHaveAttribute("aria-disabled", "true");
    // Busy, not disabled: the key that started the save keeps the keyboard.
    expect(chat).toHaveFocus();
    fireEvent.keyDown(hostGroup(), { key: "ArrowLeft" });
    expect(chat).toHaveAttribute("aria-checked", "true");
    expect(screen.queryByText("Saving…")).toBeNull();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, DEFAULT_HOST_SPINNER_DELAY_MS + 50));
    });
    expect(screen.getByText("Saving…")).toBeVisible();
    await act(async () => releaseSave?.());
    await waitFor(() => expect(screen.queryByText("Saving…")).toBeNull());
    expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
    expect(saves).toEqual([{
      initialPrompt: "Keep changes local.",
      autoClose: false,
      defaultHost: "t3_thread",
    }]);
  });

  it("a host save sends the saved prompt, never the unsaved draft", async () => {
    renderPanel();
    const prompt = await screen.findByRole("textbox", { name: "Conversation starter prompt" });
    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    fireEvent.change(prompt, { target: { value: "An unsaved draft" } });
    fireEvent.click(screen.getByRole("radio", { name: "Chat" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0]).toMatchObject({ initialPrompt: "Keep changes local.", defaultHost: "t3_thread" });
    expect(operations).toEqual(["UpdateInstantLaunchDefaultHost"]);
  });

  it("Save failed: the saved value comes back with an error and Retry", async () => {
    saveAnswer = "fail";
    vi.spyOn(console, "warn").mockImplementation(() => {});
    renderPanel();
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" })).toBeEnabled());
    fireEvent.click(screen.getByRole("radio", { name: "Chat" }));
    const error = await screen.findByText(/The default host was not saved, so it is still Terminal\./);
    expect(error).toBeVisible();
    expect(screen.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
    expect(hostGroup().getAttribute("aria-describedby")).toContain(
      error.closest("[id]")!.id,
    );

    saveAnswer = "answer";
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" }))
      .toHaveAttribute("aria-checked", "true"));
    expect(saves.map((save) => save.defaultHost)).toEqual(["t3_thread", "t3_thread"]);
    expect(screen.queryByText(/was not saved/)).toBeNull();
  });

  it("Chat unavailable: Chat stays choosable and a note describes the group", async () => {
    renderPanel();
    const note = await screen.findByText(/Chat host is not running\./);
    expect(note).toBeVisible();
    expect(hostGroup().getAttribute("aria-describedby")).toContain(note.id);
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" })).toBeEnabled());
    act(() => chatHostStatusStore.setState({ status: CHAT_HOST_READY }));
    expect(screen.queryByText(/Chat host is not running\./)).toBeNull();
  });

  it("Hidden: a build without chat shows no Default host", async () => {
    gate.chatOffered = false;
    renderPanel();
    await screen.findByRole("textbox", { name: "Conversation starter prompt" });
    expect(screen.queryByRole("heading", { name: "New agents start in" })).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: "New agents start in" })).toBeNull();
  });

  it("a starter prompt save leaves the host out, so the server keeps it", async () => {
    stored.default_host = "t3_thread";
    renderPanel();
    const prompt = await screen.findByRole("textbox", { name: "Conversation starter prompt" });
    await waitFor(() => expect(prompt).toHaveValue("Keep changes local."));
    fireEvent.change(prompt, { target: { value: "Run focused tests." } });
    fireEvent.click(screen.getByRole("button", { name: "Save conversation settings" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0]).toEqual({ initialPrompt: "Run focused tests.", autoClose: false });
    // Its own document, which never names the host: an unsupplied variable would reach the server as null.
    expect(operations).toEqual(["UpdateInstantLaunchSetting"]);
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" }))
      .toHaveAttribute("aria-checked", "true"));
  });
});

describe("Settings > Conversations, Chat host panel (Phase 5)", () => {
  const hostFailed = (reason: string) => ({ state: "failed", reason, found: null, expected: null }) as const;

  beforeEach(() => {
    gate.chatOffered = true;
    stored = { initial_prompt: "Keep changes local.", auto_close: false, default_host: "t3_thread" };
    saves = [];
    operations = [];
    readAnswer = "answer";
    saveAnswer = "answer";
    installRuntime();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
  });

  afterEach(() => {
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    uninstallChatHostRuntime();
  });

  async function renderWith(install: ReturnType<typeof fakeInstallRuntime> | null, host?: Parameters<typeof installChatHostRuntime>[1]) {
    installChatHostRuntime(install, host);
    startChatHostStatus();
    renderPanel();
    await screen.findByRole("textbox", { name: "Conversation starter prompt" });
    await act(async () => {
      for (let tick = 0; tick < 6; tick += 1) await Promise.resolve();
    });
  }

  it("places the panel under Default host when the runtime installs a chat host", async () => {
    await renderWith(fakeInstallRuntime(installStatus("notInstalled")));
    const panel = screen.getByTestId("chat-host-install-panel");
    expect(panel).toHaveTextContent("Chat runs in T3 Code 0.1.14, a one-time 150 MB download from GitHub.");
    expect(hostGroup().compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("has no panel where the runtime installs nothing (browser)", async () => {
    await renderWith(null);
    expect(hostGroup()).toBeVisible();
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
  });

  it("hides both Default host and the panel before macOS 14 (D-46)", async () => {
    await renderWith(fakeInstallRuntime(installStatus("unsupported")));
    expect(screen.queryByRole("radiogroup", { name: "New agents start in" })).toBeNull();
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
  });

  it("points a Chat default to the download below while not installed", async () => {
    await renderWith(fakeInstallRuntime(installStatus("notInstalled")));
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true"));
    const note = screen.getByText(CHAT_NEEDS_INSTALL_NOTE);
    expect(hostGroup().getAttribute("aria-describedby")).toContain(note.id);
  });

  // #16: a complete download is finished, not downloaded again (D-45).
  it("points a Chat default to Finish installing when the download is complete", async () => {
    await renderWith(fakeInstallRuntime(installStatus("notInstalled", { complete: true })));
    await waitFor(() => expect(screen.getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true"));
    expect(screen.getByText("Chat needs the chat host. Finish installing it below.")).toBeVisible();
    expect(screen.queryByText(CHAT_NEEDS_INSTALL_NOTE)).toBeNull();
    expect(CHAT_NEEDS_FINISH_NOTE).toBe("Chat needs the chat host. Finish installing it below.");
  });

  it("says macOS would not run the installed T3 program, naming no variable (D-51)", async () => {
    await renderWith(fakeInstallRuntime(installStatus("installed")), hostFailed("spawnFailed"));
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent(
      "Chat host could not start: macOS would not run the T3 program. Reinstall it from Settings > Conversations",
    );
    expect(screen.queryByText(/TICKETRY_T3_EXECUTABLE/)).toBeNull();
  });

  it("says an installed chat host changed after it was checked", async () => {
    await renderWith(fakeInstallRuntime(installStatus("installed")), hostFailed("executableChanged"));
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent(
      "The installed chat host changed after it was checked, so Ticketry will not run it. Reinstall it from Settings > Conversations.",
    );
  });

  it("keeps today's text for an external T3 build", async () => {
    await renderWith(fakeInstallRuntime(installStatus("external")), hostFailed("spawnFailed"));
    expect(screen.getByTestId("chat-host-install-status")).toHaveTextContent("TICKETRY_T3_EXECUTABLE");
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent(
      "Check that TICKETRY_T3_EXECUTABLE names the T3 build, then Retry.",
    );
  });
});

