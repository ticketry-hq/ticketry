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
import { DEFAULT_HOST_SPINNER_DELAY_MS } from "./DefaultHostControl";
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
